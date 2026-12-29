//! Where the plugin host holds an agent's request for the person when the conversation's
//! approval mode asks (wiki: Terminal plugin, The person's control, Decision 3; Runner plugin,
//! Agent tools): the desk the engine and the host share for a core capability that runs
//! programs as the person (`terminal.create`, `run.start`, `run.stop` on another's run).
//!
//! The engine knows the mode and the turn's cards, the host knows what a request does; they
//! meet on one [`HoldDesk`] per family:
//! - the engine opens a [`HoldTicket`] around each plugin tool call of a conversation, saying
//!   whether a request of the family in it must ask ([`HoldDesk::begin`]);
//! - the host, answering such a request the plugin makes while serving that call, asks the desk
//!   ([`HoldDesk::ask`]): it goes ahead, or the call's ticket takes the hold (`H`, what the
//!   gate's card shows) and the request is refused;
//! - when the call returns, the engine takes the hold, drops the plugin's result and holds the
//!   call on the gate's `confirmation` card. Once confirmed, the call runs again under a ticket
//!   that does not ask.
//!
//! In memory: a restart cuts the calls off anyway.

use crate::ids::ConversationId;
use crate::plugin::names::PluginId;
use std::sync::{Mutex, MutexGuard};

/// What [`HoldDesk::ask`] answers the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldVerdict {
    /// The approval mode lets this request go ahead.
    Go,
    /// Held on the call's ticket: the engine shows the card when the call returns. The host
    /// refuses the request.
    Held,
    /// No call of that plugin is under way for the conversation (no engine opened one, or the
    /// call was stopped): the host refuses, as nobody could be asked.
    NoCall,
}

/// The tickets of the plugin tool calls under way, for one family of held requests whose card
/// shows an `H`.
#[derive(Debug)]
pub struct HoldDesk<H> {
    state: Mutex<State<H>>,
}

impl<H> Default for HoldDesk<H> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                next: 0,
                calls: Vec::new(),
            }),
        }
    }
}

#[derive(Debug)]
struct State<H> {
    next: u64,
    calls: Vec<Open<H>>,
}

#[derive(Debug)]
struct Open<H> {
    key: u64,
    conversation: ConversationId,
    plugin: PluginId,
    asks: bool,
    /// The one request a call that asks lets through ([`HoldDesk::begin_allowing`]).
    allowed: Option<H>,
    held: Option<H>,
}

impl<H> HoldDesk<H> {
    fn lock(&self) -> MutexGuard<'_, State<H>> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Opens a ticket for a tool call of `plugin` made by a turn of `conversation`; `asks` says
    /// whether a request of the family during it must wait for the person. Closed when dropped.
    pub fn begin(
        &self,
        conversation: &ConversationId,
        plugin: &PluginId,
        asks: bool,
    ) -> HoldTicket<'_, H> {
        self.open(conversation, plugin, asks, None)
    }

    /// A ticket that asks, except for the one request `allowed`: the run again of a call whose
    /// held request the approval level let through once judged. A request other than the one
    /// judged (the plugin asks for another program this time) is held again, to be judged too.
    pub fn begin_allowing(
        &self,
        conversation: &ConversationId,
        plugin: &PluginId,
        allowed: H,
    ) -> HoldTicket<'_, H> {
        self.open(conversation, plugin, true, Some(allowed))
    }

    fn open(
        &self,
        conversation: &ConversationId,
        plugin: &PluginId,
        asks: bool,
        allowed: Option<H>,
    ) -> HoldTicket<'_, H> {
        let mut state = self.lock();
        state.next += 1;
        let key = state.next;
        state.calls.push(Open {
            key,
            conversation: conversation.clone(),
            plugin: plugin.clone(),
            asks,
            allowed,
            held: None,
        });
        HoldTicket { desk: self, key }
    }
}

impl<H: PartialEq> HoldDesk<H> {
    /// Whether an agent of `conversation` may do what `hold` describes now, from a call of
    /// `plugin`. The call under way decides; one that asks keeps the first hold and refuses
    /// any other request of the family meanwhile.
    ///
    /// A request names its conversation and plugin, not its call. While two calls of one
    /// plugin are open in a conversation (the engine runs them one after another today), the
    /// strictest decides: when any of them asks, the request is held on the oldest that asks,
    /// so a ticket that does not ask (a confirmed re-run) never lets another call's request
    /// skip the approval mode.
    pub fn ask(&self, conversation: &ConversationId, plugin: &PluginId, hold: H) -> HoldVerdict {
        let mut state = self.lock();
        let mut open = state
            .calls
            .iter_mut()
            .filter(|c| &c.conversation == conversation && &c.plugin == plugin)
            .peekable();
        if open.peek().is_none() {
            return HoldVerdict::NoCall;
        }
        match open.find(|c| c.asks) {
            None => HoldVerdict::Go,
            Some(asking) if asking.allowed.as_ref() == Some(&hold) => HoldVerdict::Go,
            Some(asking) => {
                asking.held.get_or_insert(hold);
                HoldVerdict::Held
            }
        }
    }
}

/// A plugin tool call under way: the request held during it is kept for it.
#[derive(Debug)]
pub struct HoldTicket<'a, H> {
    desk: &'a HoldDesk<H>,
    key: u64,
}

impl<H> HoldTicket<'_, H> {
    /// The request held during this call, taken.
    pub fn take(&self) -> Option<H> {
        let mut state = self.desk.lock();
        let open = state.calls.iter_mut().find(|c| c.key == self.key)?;
        open.held.take()
    }
}

impl<H> Drop for HoldTicket<'_, H> {
    fn drop(&mut self) {
        self.desk.lock().calls.retain(|c| c.key != self.key);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    fn conv() -> ConversationId {
        ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap()
    }

    fn plugin() -> PluginId {
        PluginId::parse("terminal").unwrap()
    }

    #[test]
    fn the_call_s_ticket_decides_and_keeps_the_first_hold() {
        let desk = HoldDesk::<&str>::default();
        assert_eq!(desk.ask(&conv(), &plugin(), "a"), HoldVerdict::NoCall);
        let free = desk.begin(&conv(), &plugin(), false);
        assert_eq!(desk.ask(&conv(), &plugin(), "a"), HoldVerdict::Go);
        drop(free);
        let asking = desk.begin(&conv(), &plugin(), true);
        assert_eq!(desk.ask(&conv(), &plugin(), "a"), HoldVerdict::Held);
        assert_eq!(desk.ask(&conv(), &plugin(), "b"), HoldVerdict::Held);
        assert_eq!(asking.take(), Some("a"));
        drop(asking);
        assert_eq!(desk.ask(&conv(), &plugin(), "a"), HoldVerdict::NoCall);
    }

    #[test]
    fn with_two_calls_of_a_plugin_open_one_that_asks_is_never_skipped() {
        let desk = HoldDesk::<&str>::default();
        // An older confirmed re-run, which does not ask, and a newer call that does.
        let rerun = desk.begin(&conv(), &plugin(), false);
        let asking = desk.begin(&conv(), &plugin(), true);
        assert_eq!(desk.ask(&conv(), &plugin(), "a"), HoldVerdict::Held);
        assert_eq!(rerun.take(), None);
        assert_eq!(asking.take(), Some("a"));
    }

    #[test]
    fn a_run_again_lets_through_only_the_request_that_was_judged() {
        let desk = HoldDesk::<&str>::default();
        let again = desk.begin_allowing(&conv(), &plugin(), "a");
        assert_eq!(desk.ask(&conv(), &plugin(), "a"), HoldVerdict::Go);
        assert_eq!(desk.ask(&conv(), &plugin(), "b"), HoldVerdict::Held);
        assert_eq!(again.take(), Some("b"));
    }
}
