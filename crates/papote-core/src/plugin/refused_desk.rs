//! Where a refusal goes (wiki: Core tools and cards › `permission-refused`): to the turn whose
//! tool call hit it, or, outside any turn, to a notification.
//!
//! A runner serves one message at a time and reports a use before it answers the call, on the
//! same channel; it marks the reports made while it served a `tools/call`
//! ([`Activity::in_tool_call`]). The engine opens a [`CallTicket`] around each plugin tool
//! call; a marked refusal is given to the oldest ticket open for that plugin in that workspace,
//! and the engine takes it when the call returns. So the desk never touches the store: it is
//! fed synchronously by the plugin host's event sink and must not block.
//!
//! Two turns calling the same plugin in the same workspace at once are told apart only by
//! order: the runner serves the calls in the order the host sends them, which is the order the
//! tickets were opened, save for a race of a few instructions between two turns.
//!
//! A refusal outside any turn (a status handler, a view's call) has no conversation to hold a
//! card: it is logged by Activity, and shown once, for the server's life, as a [`Notice`]
//! naming the plugin and the target. A plugin picks its targets, so it could raise one saved
//! notice per host it makes up: at most [`MAX_NOTICED`] are shown per plugin and workspace,
//! the last saying that the others are only in Activity. That also bounds what the desk keeps.
//! Within one call, at most [`MAX_PER_CALL`] distinct refusals are kept for its cards.
//!
//! A notice names the plugin as its manifest does, says how to allow what was refused (Grant
//! again or Unblock on the plugin's page, else Always allow on a card), and none is raised for
//! an item the manifest marks optional ([`super::refused_notice`]); inside a tool call such an
//! item still gets its card. All of it is asked of [`PluginFacts`] with the desk's lock
//! released, so the desk never holds its lock across another's.

use super::activity::Activity;
use super::missing_program::MissingProgram;
use super::names::{GrantOwner, PluginId};
use super::refused::Refusal;
use super::refused_notice::{self, PluginFacts};
use crate::ids::WorkspaceSlug;
use crate::view::{EventSink, Notice};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

/// The distinct refusals outside a turn noticed per plugin and workspace, for the server's
/// life; the next ones are only logged.
pub const MAX_NOTICED: usize = 5;

/// The distinct refusals one tool call keeps for its cards; the next ones are only logged.
pub const MAX_PER_CALL: usize = 50;

/// The end of the last refusal notice of a plugin in a workspace ([`MAX_NOTICED`]); the body
/// before it says how to allow it ([`refused_notice::body`]).
const LAST_NOTICE: &str =
    " Its other refusals here are only listed in Activity, until Papote restarts.";

/// Tool calls under way and the refusals they hit; the notices already shown.
#[derive(Default)]
pub struct RefusalDesk {
    state: Mutex<State>,
    /// Where notices go; `None`: only logged (a desk not wired to a server).
    sink: Option<Arc<dyn EventSink>>,
    /// What is known of a plugin's manifest; `None`: nothing (its id names it, no item is
    /// optional).
    facts: Option<Arc<dyn PluginFacts>>,
}

#[derive(Default)]
struct State {
    next: u64,
    calls: Vec<Open>,
    /// The refusals noticed, by workspace and plugin: at most [`MAX_NOTICED`] each.
    noticed: HashMap<(WorkspaceSlug, GrantOwner), Vec<Refusal>>,
    missing: HashSet<(WorkspaceSlug, MissingProgram)>,
}

struct Open {
    key: u64,
    workspace: WorkspaceSlug,
    plugin: PluginId,
    refused: Vec<Refusal>,
}

impl RefusalDesk {
    /// A desk whose notices go to `sink` (the server's hub).
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        Self {
            state: Mutex::default(),
            sink: Some(sink),
            facts: None,
        }
    }

    /// Names plugins in notices as `facts` does, and raises none for an item it says optional.
    pub fn with_facts(mut self, facts: Arc<dyn PluginFacts>) -> Self {
        self.facts = Some(facts);
        self
    }

    /// The name of `owner` as its manifest says it; its id when nothing is known of it.
    fn name(&self, owner: &GrantOwner) -> String {
        let known = self.facts.as_ref().zip(owner.plugin());
        known
            .and_then(|(facts, plugin)| facts.name(&plugin))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| owner.to_string())
    }

    /// Whether the manifest of `refusal`'s plugin marks what was refused optional.
    fn is_optional(&self, refusal: &Refusal) -> bool {
        match (&self.facts, refusal.plugin.plugin(), refusal.item()) {
            (Some(facts), Some(plugin), Some(item)) => facts.is_optional(&plugin, &item),
            _ => false,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Opens a ticket for a tool call of `plugin` in `workspace`, closed when dropped.
    pub fn begin(&self, workspace: &WorkspaceSlug, plugin: &PluginId) -> CallTicket<'_> {
        let mut state = self.lock();
        state.next += 1;
        let key = state.next;
        state.calls.push(Open {
            key,
            workspace: workspace.clone(),
            plugin: plugin.clone(),
            refused: Vec::new(),
        });
        CallTicket { desk: self, key }
    }

    /// Takes one `activity` from the plugin host. Anything but a refusal a grant would cure is
    /// ignored here (Activity logs it). Never blocks.
    pub fn report(&self, activity: &Activity) {
        if let Some(missing) = MissingProgram::of(activity) {
            self.notice_missing(activity, missing);
            return;
        }
        let Some(refusal) = Refusal::of(activity) else {
            return;
        };
        // Outside a turn, an optional item raises no notice and takes none of the plugin's.
        if !activity.in_tool_call && self.is_optional(&refusal) {
            return;
        }
        let mut state = self.lock();
        if activity.in_tool_call {
            let open = state
                .calls
                .iter_mut()
                .find(|c| c.workspace == activity.workspace && activity.plugin == c.plugin);
            // No ticket: the call was stopped meanwhile; Activity has the line. A repeat or one
            // past the cap: Activity has it too.
            if let Some(open) = open
                && open.refused.len() < MAX_PER_CALL
                && !open.refused.contains(&refusal)
            {
                open.refused.push(refusal);
            }
            return;
        }
        let key = (activity.workspace.clone(), refusal.plugin.clone());
        let noticed = state.noticed.entry(key).or_default();
        if noticed.len() >= MAX_NOTICED || noticed.contains(&refusal) {
            return;
        }
        noticed.push(refusal.clone());
        let last = noticed.len() == MAX_NOTICED;
        drop(state);
        if let Some(sink) = &self.sink {
            let name = self.name(&refusal.plugin);
            let cure = refused_notice::cure(self.facts.as_deref(), &activity.workspace, &refusal);
            let mut body = refused_notice::body(&refusal, &name, cure);
            if last {
                body.push_str(LAST_NOTICE);
            }
            sink.notice(Notice {
                workspace: activity.workspace.clone(),
                title: refused_notice::title(&refusal, &name),
                body: Some(body),
                refused: Some(refusal),
                secret_store_locked: false,
                program_missing: None,
            });
        }
    }
}

impl RefusalDesk {
    /// Tells the person, once per workspace, plugin, program and reason for the server's life,
    /// that a granted program is missing, in a turn or not: the shell offers **Detect again**
    /// ([`super::missing_program`]). The tool call's result already tells the agent.
    fn notice_missing(&self, activity: &Activity, missing: MissingProgram) {
        let first = self
            .lock()
            .missing
            .insert((activity.workspace.clone(), missing.clone()));
        if let (true, Some(sink)) = (first, &self.sink) {
            sink.notice(Notice {
                workspace: activity.workspace.clone(),
                title: missing.title(&self.name(&activity.plugin)),
                body: Some(missing.body()),
                refused: None,
                secret_store_locked: false,
                program_missing: Some(missing),
            });
        }
    }
}

/// A plugin tool call under way: the refusals reported while it runs are kept for it.
pub struct CallTicket<'a> {
    desk: &'a RefusalDesk,
    key: u64,
}

impl CallTicket<'_> {
    /// The refusals reported for this call so far, each once, in order, at most
    /// [`MAX_PER_CALL`]; they are taken.
    pub fn take(&self) -> Vec<Refusal> {
        let mut state = self.desk.lock();
        match state.calls.iter_mut().find(|c| c.key == self.key) {
            Some(open) => std::mem::take(&mut open.refused),
            None => Vec::new(),
        }
    }
}

impl Drop for CallTicket<'_> {
    fn drop(&mut self) {
        self.desk.lock().calls.retain(|c| c.key != self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::activity::{ActivityInterface, ActivityOutcome};
    use crate::plugin::event::PluginEvent;
    use crate::view::{PatchOp, Topic};

    #[derive(Default)]
    struct Notices(Mutex<Vec<Notice>>);

    impl EventSink for Notices {
        fn publish(&self, _: &Topic, _: Vec<PatchOp>) {}
        fn plugin_event(&self, _: PluginEvent) {}
        fn notice(&self, notice: Notice) {
            self.0.lock().unwrap().push(notice);
        }
    }

    /// `git` is named Git, asks for `network:https://a.org` and has `https://b.org` blocked;
    /// `gemini` is named Gemini and asks for `program:gemini` as optional.
    struct Manifests;

    type Item = crate::permission_items::Item;

    impl PluginFacts for Manifests {
        fn name(&self, plugin: &PluginId) -> Option<String> {
            let names = [("git", "Git"), ("gemini", "Gemini")];
            let known = names.iter().find(|(id, _)| *id == plugin.as_str());
            known.map(|(_, name)| (*name).to_owned())
        }
        fn is_optional(&self, plugin: &PluginId, item: &Item) -> bool {
            plugin.as_str() == "gemini" && item.to_string() == "program:gemini"
        }
        fn asks_for(&self, plugin: &PluginId, item: &Item) -> bool {
            self.is_optional(plugin, item)
                || (plugin.as_str() == "git" && item.to_string() == "network:https://a.org")
        }
        fn is_blocked(&self, ws: &WorkspaceSlug, plugin: &PluginId, item: &Item) -> bool {
            let here = ws.as_str() == "main" && plugin.as_str() == "git";
            here && item.to_string() == "network:https://b.org"
        }
    }

    fn program(plugin: &str, name: &str, in_call: bool) -> Activity {
        let mut a = refused(plugin, name, in_call);
        a.interface = ActivityInterface::Process;
        a
    }

    fn refused(plugin: &str, target: &str, in_call: bool) -> Activity {
        let mut a = Activity::one(
            WorkspaceSlug::parse("main").unwrap(),
            PluginId::parse(plugin).unwrap(),
            ActivityInterface::Http,
            target.into(),
            ActivityOutcome::Refused,
            0,
            None,
        );
        a.not_granted = true;
        a.in_tool_call = in_call;
        a
    }

    #[test]
    fn a_refusal_in_a_call_goes_to_the_oldest_ticket_of_that_plugin() {
        let desk = RefusalDesk::default();
        let ws = WorkspaceSlug::parse("main").unwrap();
        let git = PluginId::parse("git").unwrap();
        let other = desk.begin(&ws, &PluginId::parse("demo").unwrap());
        let first = desk.begin(&ws, &git);
        let second = desk.begin(&ws, &git);
        desk.report(&refused("git", "https://a.org:443/x", true));
        desk.report(&refused("git", "https://a.org:443/y", true));
        let taken = first.take();
        assert_eq!(taken.len(), 1, "the same host twice is one refusal");
        assert_eq!(taken[0].target, "https://a.org");
        assert!(first.take().is_empty(), "taken once");
        assert!(second.take().is_empty() && other.take().is_empty());
        drop(first);
        desk.report(&refused("git", "https://b.org:8443/", true));
        assert_eq!(second.take()[0].target, "https://b.org:8443");
        drop(second);
        // No ticket left: nothing is kept, nothing is noticed.
        desk.report(&refused("git", "https://c.org:443/", true));
    }

    #[test]
    fn a_refusal_outside_a_turn_is_noticed_once() {
        let sink = Arc::new(Notices::default());
        let desk = RefusalDesk::new(sink.clone()).with_facts(Arc::new(Manifests));
        let ws = WorkspaceSlug::parse("main").unwrap();
        let ticket = desk.begin(&ws, &PluginId::parse("git").unwrap());
        // A view's call while a tool call is under way: not the call's.
        desk.report(&refused("git", "https://a.org:443/x", false));
        desk.report(&refused("git", "https://a.org:443/y", false));
        assert!(ticket.take().is_empty());
        let notices = sink.0.lock().unwrap().clone();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "Git could not connect to https://a.org");
        assert_eq!(
            notices[0].body.as_deref(),
            Some(
                "Git is not allowed to connect to https://a.org in this workspace. To allow it, \
                 open Git's settings (Settings › Plugins › Git) and press Grant again beside it \
                 under What it may touch."
            )
        );
        assert_eq!(
            notices[0].refused.as_ref().map(|r| r.target.as_str()),
            Some("https://a.org")
        );
        // An allowed use or a refusal no grant would cure is not one.
        let mut internal = refused("git", "https://z.org:443/", false);
        internal.not_granted = false;
        desk.report(&internal);
        assert_eq!(sink.0.lock().unwrap().len(), 1);
        // A blocked host says to unblock it; one the manifest does not ask for, to use a card.
        desk.report(&refused("git", "https://b.org:443/", false));
        desk.report(&refused("git", "https://c.org:443/", false));
        let notices = sink.0.lock().unwrap().clone();
        let body = |i: usize| notices[i].body.clone().unwrap_or_default();
        assert!(
            body(1).contains("It is blocked") && body(1).contains("Unblock"),
            "{}",
            body(1)
        );
        assert!(
            body(2).ends_with(
                "choose Always allow on the card shown when an agent's tool call needs it."
            ),
            "{}",
            body(2)
        );
    }

    #[test]
    fn an_optional_item_raises_no_notice_but_still_a_card_inside_a_tool_call() {
        let sink = Arc::new(Notices::default());
        let desk = RefusalDesk::new(sink.clone()).with_facts(Arc::new(Manifests));
        let ws = WorkspaceSlug::parse("main").unwrap();
        desk.report(&program("gemini", "gemini", false));
        assert!(
            sink.0.lock().unwrap().is_empty(),
            "left unticked on purpose"
        );
        assert!(desk.lock().noticed.is_empty(), "and it takes no slot");
        let ticket = desk.begin(&ws, &PluginId::parse("gemini").unwrap());
        desk.report(&program("gemini", "gemini", true));
        assert_eq!(
            ticket.take()[0].target,
            "gemini",
            "the agent's call gets its card"
        );
        // A required item is noticed under the plugin's name; an unknown plugin under its id.
        desk.report(&program("gemini", "node", false));
        desk.report(&program("demo", "gemini", false));
        let notices = sink.0.lock().unwrap().clone();
        let titles: Vec<&str> = notices.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Gemini could not run node", "demo could not run gemini"]
        );
    }

    #[test]
    fn a_plugin_making_up_targets_raises_a_bounded_number_of_notices() {
        let sink = Arc::new(Notices::default());
        let desk = RefusalDesk::new(sink.clone());
        for n in 0..40 {
            desk.report(&refused(
                "git",
                &format!("https://a{n}.example:443/"),
                false,
            ));
        }
        let notices = sink.0.lock().unwrap().clone();
        assert_eq!(notices.len(), MAX_NOTICED);
        let last = notices[MAX_NOTICED - 1].body.as_deref().unwrap_or_default();
        assert!(last.contains("only listed in Activity"), "{last}");
        // Another plugin has its own count.
        desk.report(&refused("demo", "https://a0.example:443/", false));
        assert_eq!(sink.0.lock().unwrap().len(), MAX_NOTICED + 1);
        let kept: usize = desk.lock().noticed.values().map(Vec::len).sum();
        assert_eq!(kept, MAX_NOTICED + 1, "what the desk keeps is bounded too");
    }

    #[test]
    fn a_call_keeps_each_refusal_once_and_a_bounded_number_of_them() {
        let desk = RefusalDesk::default();
        let ws = WorkspaceSlug::parse("main").unwrap();
        let ticket = desk.begin(&ws, &PluginId::parse("git").unwrap());
        for _ in 0..3 {
            desk.report(&refused("git", "https://a.org:443/", true));
        }
        assert_eq!(
            desk.lock().calls[0].refused.len(),
            1,
            "a repeat is not stored"
        );
        for n in 0..(MAX_PER_CALL * 2) {
            desk.report(&refused("git", &format!("https://b{n}.org:443/"), true));
        }
        let taken = ticket.take();
        assert_eq!(taken.len(), MAX_PER_CALL);
        assert_eq!(taken[0].target, "https://a.org");
    }

    #[test]
    fn a_missing_program_is_noticed_once_with_detect_again() {
        let sink = Arc::new(Notices::default());
        let desk = RefusalDesk::new(sink.clone());
        let ws = WorkspaceSlug::parse("main").unwrap();
        let mut gone = Activity::one(
            ws.clone(),
            PluginId::parse("files").unwrap(),
            ActivityInterface::Process,
            "rg".into(),
            ActivityOutcome::Failed,
            0,
            Some("program-missing: rg is no longer at /bin/rg: detect the programs again".into()),
        );
        // In a tool call too: no card exists for it, the notice is the way to Detect again.
        gone.in_tool_call = true;
        let ticket = desk.begin(&ws, &PluginId::parse("files").unwrap());
        desk.report(&gone);
        desk.report(&gone);
        assert!(ticket.take().is_empty(), "not a refusal of the call");
        let notices = sink.0.lock().unwrap().clone();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "files could not run rg: it is missing");
        let missing = notices[0].program_missing.as_ref().unwrap();
        assert_eq!(
            (missing.plugin.as_str(), missing.program.as_str()),
            ("files", "rg")
        );
        assert!(notices[0].refused.is_none());
    }
}
