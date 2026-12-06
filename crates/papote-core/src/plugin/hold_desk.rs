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
        let mut state = self.lock();
        state.next += 1;
        let key = state.next;
        state.calls.push(Open {
            key,
            conversation: conversation.clone(),
            plugin: plugin.clone(),
            asks,
            held: None,
        });
        HoldTicket { desk: self, key }
    }

    /// Whether an agent of `conversation` may do what `hold` describes now, from a call of
    /// `plugin`. The oldest call under way decides; one that asks keeps the first hold and
    /// refuses any other request of the family meanwhile.
    pub fn ask(&self, conversation: &ConversationId, plugin: &PluginId, hold: H) -> HoldVerdict {
        let mut state = self.lock();
        let open = state
            .calls
            .iter_mut()
            .find(|c| &c.conversation == conversation && &c.plugin == plugin);
        match open {
            None => HoldVerdict::NoCall,
            Some(open) if !open.asks => HoldVerdict::Go,
            Some(open) => {
                open.held.get_or_insert(hold);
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
