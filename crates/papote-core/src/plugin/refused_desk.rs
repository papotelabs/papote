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
//! naming the plugin and the target.

use super::activity::Activity;
use super::missing_program::MissingProgram;
use super::names::PluginId;
use super::refused::Refusal;
use crate::ids::WorkspaceSlug;
use crate::view::{EventSink, Notice};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

/// Tool calls under way and the refusals they hit; the notices already shown.
#[derive(Default)]
pub struct RefusalDesk {
    state: Mutex<State>,
    /// Where notices go; `None`: only logged (a desk not wired to a server).
    sink: Option<Arc<dyn EventSink>>,
}

#[derive(Default)]
struct State {
    next: u64,
    calls: Vec<Open>,
    noticed: HashSet<(WorkspaceSlug, Refusal)>,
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
        let mut state = self.lock();
        if activity.in_tool_call {
            let open = state
                .calls
                .iter_mut()
                .find(|c| c.workspace == activity.workspace && activity.plugin == c.plugin);
            // No ticket: the call was stopped meanwhile; Activity has the line.
            if let Some(open) = open {
                open.refused.push(refusal);
            }
            return;
        }
        if !state
            .noticed
            .insert((activity.workspace.clone(), refusal.clone()))
        {
            return;
        }
        drop(state);
        if let Some(sink) = &self.sink {
            sink.notice(Notice {
                workspace: activity.workspace.clone(),
                title: refusal.fallback(),
                body: Some(
                    "Removing the plugin on its store page takes back everything it was granted."
                        .to_owned(),
                ),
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
                title: missing.title(),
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
    /// The refusals reported for this call so far, each once, in order; they are taken.
    pub fn take(&self) -> Vec<Refusal> {
        let mut state = self.desk.lock();
        let Some(open) = state.calls.iter_mut().find(|c| c.key == self.key) else {
            return Vec::new();
        };
        let mut out: Vec<Refusal> = Vec::new();
        for r in std::mem::take(&mut open.refused) {
            if !out.contains(&r) {
                out.push(r);
            }
        }
        out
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
        let desk = RefusalDesk::new(sink.clone());
        let ws = WorkspaceSlug::parse("main").unwrap();
        let ticket = desk.begin(&ws, &PluginId::parse("git").unwrap());
        // A view's call while a tool call is under way: not the call's.
        desk.report(&refused("git", "https://a.org:443/x", false));
        desk.report(&refused("git", "https://a.org:443/y", false));
        assert!(ticket.take().is_empty());
        let notices = sink.0.lock().unwrap().clone();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "git was refused network https://a.org.");
        assert_eq!(
            notices[0].body.as_deref(),
            Some("Removing the plugin on its store page takes back everything it was granted.")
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
        assert_eq!(notices[0].title, "files could not run rg: it is missing.");
        let missing = notices[0].program_missing.as_ref().unwrap();
        assert_eq!(
            (missing.plugin.as_str(), missing.program.as_str()),
            ("files", "rg")
        );
        assert!(notices[0].refused.is_none());
    }
}
