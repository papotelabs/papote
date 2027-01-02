//! Who sent each message a plugin's process is serving (wiki: Browser plugin, decisions 14 and
//! 16): an agent's tool call, for its conversation, or one of the plugin's views. A request the
//! process makes while serving one of them may act for that caller; the `browser.*` family uses
//! it to choose whose page, so a plugin never names it and never reaches a page that is not its
//! caller's. Only a view the manifest marks `actsForPerson` acts for the person; any other
//! view's call is still recorded, so its refusal can say why.
//!
//! One table per process, keyed by the JSON-RPC id the host's [`crate::client::Client`] gave the
//! message: an entry lives exactly as long as the host waits for that message's answer (it is
//! gone once answered, timed out, or dropped by a stopped turn). A message sent without a caller
//! (a slot, link or search call, a status refresh) has no entry, nor has a timer's tick.

use papote_core::ids::ConversationId;
use papote_core::plugin::browser::PageOwner;
use papote_core::plugin::contribute::Contributions;
use papote_core::plugin::view_ref::ViewRef;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

/// Who a message to a plugin was sent for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Caller {
    /// A `tools/call` made by a turn of this conversation, with the working folder the engine
    /// gave it (`_meta["papote/workingFolder"]`): the conversation's own, when it has one. A
    /// terminal an agent opens may start there or in the workspace's folder.
    Tool(ConversationId, Option<PathBuf>),
    /// A `plugin.call` from a view the manifest marks `actsForPerson`: the person, acting in
    /// the shell.
    Person,
    /// A `plugin.call` from a view that does not act for the person, or one that named no view.
    View(Option<ViewRef>),
    /// The core's `<handler>.end` call of a working-folder end action, made because the person
    /// pressed End on this conversation (the id is the core's, never the plugin's). It lets the
    /// plugin attach conversation meta items to that one conversation ([`crate::requests_conversation_meta`])
    /// and nothing else: it acts for no browser page, run or terminal.
    Ending(ConversationId),
}

impl Caller {
    /// The caller of a `plugin.call` the shell says `view` made, checked against the plugin's
    /// `contribute`: a view the manifest does not declare is refused (`Err`, why).
    pub(crate) fn of_view(
        contribute: &Contributions,
        view: Option<&ViewRef>,
    ) -> Result<Self, String> {
        match view {
            None => Ok(Self::View(None)),
            Some(v) if contribute.acts_for_person(v)? => Ok(Self::Person),
            Some(v) => Ok(Self::View(Some(v.clone()))),
        }
    }

    /// Whose browser page this caller's requests act on; `Err` (why) for a view that does not
    /// act for the person.
    pub(crate) fn page_owner(&self) -> Result<PageOwner, String> {
        match self {
            Self::Tool(conversation, _) => Ok(PageOwner::Conversation(conversation.clone())),
            Self::Person => Ok(PageOwner::Person),
            Self::View(Some(view)) => Err(format!(
                "the plugin's view {view} does not act for the person (its manifest entry has \
                 no `actsForPerson: true`)"
            )),
            Self::View(None) => {
                Err("the view's call names no view, so it does not act for the person".to_owned())
            }
            Self::Ending(_) => {
                Err("an end action acts for no page, run or terminal of the person's".to_owned())
            }
        }
    }
}

/// The callers of the messages a process has not answered yet, by their id.
#[derive(Debug, Clone, Default)]
pub(crate) struct Callers {
    callers: Arc<Mutex<HashMap<u64, Caller>>>,
    /// How many questions the process asked the person while serving each message, which
    /// pause that message's timeout ([`Callers::hold`]).
    holds: Arc<Mutex<HashMap<u64, usize>>>,
    /// Woken each time a hold begins or ends, so a waiting call re-reads whether it is paused.
    changed: Arc<tokio::sync::Notify>,
}

impl Callers {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Caller>> {
        self.callers.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Pauses the timeout of message `id` until the returned guard is dropped: the process
    /// waits for the person (wiki: Permissions and approval levels › 5, Details).
    pub(crate) fn hold(&self, id: u64) -> Held<'_> {
        *self
            .holds
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(id)
            .or_insert(0) += 1;
        self.changed.notify_waiters();
        Held { callers: self, id }
    }

    /// Whether the timeout of message `id` is paused now.
    pub(crate) fn is_held(&self, id: u64) -> bool {
        self.holds
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&id)
            .is_some_and(|n| *n > 0)
    }

    /// Resolves the next time a hold begins or ends. Create it before reading
    /// [`Callers::is_held`], so a change in between is not missed.
    pub(crate) fn changed(&self) -> tokio::sync::futures::Notified<'_> {
        self.changed.notified()
    }

    /// The caller of message `id`, while it is being waited for.
    pub(crate) fn of(&self, id: u64) -> Option<Caller> {
        self.lock().get(&id).cloned()
    }

    /// Runs `act` while message `id` is still waited for, holding the table so the wait cannot
    /// end meanwhile; `None`, `act` not run, once it ended (answered, timed out, or its turn
    /// stopped). For what the person granted a call: an answer nobody reads grants nothing.
    pub(crate) fn while_waited<T>(&self, id: u64, act: impl FnOnce() -> T) -> Option<T> {
        let callers = self.lock();
        callers.contains_key(&id).then(act)
    }

    /// Records `caller` for message `id` until the returned guard is dropped.
    pub(crate) fn enter(&self, id: u64, caller: Caller) -> Entered<'_> {
        self.lock().insert(id, caller);
        Entered { callers: self, id }
    }
}

/// Ends a pause of a message's timeout when dropped.
pub(crate) struct Held<'a> {
    callers: &'a Callers,
    id: u64,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut holds = self.callers.holds.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(n) = holds.get_mut(&self.id) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                holds.remove(&self.id);
            }
        }
        drop(holds);
        self.callers.changed.notify_waiters();
    }
}

/// Removes its message's caller when dropped: the host no longer waits for the answer.
pub(crate) struct Entered<'a> {
    callers: &'a Callers,
    id: u64,
}

impl Drop for Entered<'_> {
    fn drop(&mut self) {
        self.callers.lock().remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_lives_while_its_guard_does() {
        let callers = Callers::default();
        let conversation =
            ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").unwrap_or_else(|e| panic!("{e}"));
        {
            let _entered = callers.enter(7, Caller::Tool(conversation.clone(), None));
            assert_eq!(
                callers.of(7).map(|c| c.page_owner()),
                Some(Ok(PageOwner::Conversation(conversation)))
            );
            assert_eq!(callers.of(8), None);
        }
        assert_eq!(callers.of(7), None);
        let _view = callers.enter(9, Caller::Person);
        assert_eq!(
            callers.of(9).map(|c| c.page_owner()),
            Some(Ok(PageOwner::Person))
        );
    }

    fn contribute() -> Contributions {
        let tab = |id: &str, acts: bool| {
            serde_json::from_value(serde_json::json!({ "id": id, "title": id,
                "view": "dist/tab.js", "actsForPerson": acts }))
            .unwrap_or_else(|e| panic!("{e}"))
        };
        Contributions {
            tabs: vec![tab("browser", true), tab("notes", false)],
            ..Contributions::default()
        }
    }

    fn view(text: &str) -> ViewRef {
        ViewRef::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn only_a_view_marked_in_the_manifest_acts_for_the_person() {
        let c = contribute();
        let browser = view("shell.tab:browser");
        let notes = view("shell.tab:notes");
        assert_eq!(Caller::of_view(&c, Some(&browser)), Ok(Caller::Person));
        let other = Caller::of_view(&c, Some(&notes));
        assert_eq!(other, Ok(Caller::View(Some(notes))));
        let why = other.and_then(|c| c.page_owner()).err().unwrap_or_default();
        assert!(
            why.contains("shell.tab:notes does not act for the person"),
            "{why}"
        );
        let none = Caller::of_view(&c, None);
        assert_eq!(none, Ok(Caller::View(None)));
        let why = none.and_then(|c| c.page_owner()).err().unwrap_or_default();
        assert!(why.contains("names no view"), "{why}");
        assert_eq!(
            Caller::of_view(&c, Some(&view("shell.tab:forged"))),
            Err("the plugin declares no view shell.tab:forged".to_owned())
        );
    }
}
