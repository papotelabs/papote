//! Where an agent's `open` of a host that needs the person's go-ahead is held, and what the
//! person allowed once (wiki: Browser plugin, decision 3; build piece 4).
//!
//! The plugin host and the engine share one desk, as they share the refusal desk:
//! - the engine opens a [`HoldTicket`] around each plugin tool call of a conversation;
//! - the host, answering a `browser.open` the plugin makes while serving that call, finds the
//!   host is neither local, allowed nor private, refuses the request and puts an
//!   [`OriginHold`] on the call's ticket ([`OriginDesk::hold`]);
//! - when the call returns, the engine takes the hold: it drops the plugin's result and holds
//!   the call on the gate's `confirmation` card, so the agent's call waits for the person like
//!   any gated call. **Allow once** lends the host to the conversation ([`OriginDesk::lend`]),
//!   **Always allow** adds it to the plugin's `allowedHosts`; either runs the call again.
//!
//! In memory: a restart forgets what was lent once (a restart also cuts off the calls), and
//! the engine forgets a conversation's loans when it purges the conversation.

use crate::ids::ConversationId;
use crate::plugin::names::PluginId;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard};

/// An `open` held for the person: the host asked, and the address as the agent gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginHold {
    /// The host the person is asked about, lower-case as the rules compare it.
    pub host: String,
    /// The address the agent's page was to open.
    pub url: String,
}

/// What [`OriginDesk::hold`] did with a hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// Put on the one call of the plugin under way: the person is asked when it returns.
    OnTheCall,
    /// No call of the plugin is under way for the conversation (stopped, or none was made by
    /// an agent's turn): the request is refused without asking.
    NoCall,
    /// The call already holds an `open`: this one is refused meanwhile.
    AlreadyHeld,
    /// Two calls of the plugin are under way in the conversation and the desk cannot tell
    /// which one asks: the request is refused without asking, to be tried again.
    SeveralCalls,
}

/// The holds of the tool calls under way and the hosts lent to each conversation.
#[derive(Debug, Default)]
pub struct OriginDesk {
    state: Mutex<State>,
    /// What the person shared of their tabs, and the sites they allowed for the session: the
    /// host and the engine share it with the hosts lent, as both read a conversation's rights
    /// over a page.
    pub tabs: super::TabAccess,
}

#[derive(Debug, Default)]
struct State {
    next: u64,
    calls: Vec<Open>,
    lent: HashMap<ConversationId, BTreeSet<String>>,
}

#[derive(Debug)]
struct Open {
    key: u64,
    conversation: ConversationId,
    plugin: PluginId,
    held: Option<OriginHold>,
}

impl OriginDesk {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Opens a ticket for a tool call of `plugin` made by a turn of `conversation`; closed when
    /// dropped.
    pub fn begin(&self, conversation: &ConversationId, plugin: &PluginId) -> HoldTicket<'_> {
        let mut state = self.lock();
        state.next += 1;
        let key = state.next;
        state.calls.push(Open {
            key,
            conversation: conversation.clone(),
            plugin: plugin.clone(),
            held: None,
        });
        HoldTicket { desk: self, key }
    }

    /// Puts `hold` on the call of `plugin` under way for `conversation`, when there is exactly
    /// one. The desk knows a call only by its conversation and plugin, so with two calls of the
    /// plugin under way at once (a provider bridge calling tools in parallel) it cannot tell
    /// which one made the `open`: it holds neither, rather than drop the result of a call that
    /// asked nothing ([`Held::SeveralCalls`]). Only the first `open` of a call is held.
    pub fn hold(&self, conversation: &ConversationId, plugin: &PluginId, hold: OriginHold) -> Held {
        let mut state = self.lock();
        let mut calls = state
            .calls
            .iter_mut()
            .filter(|c| &c.conversation == conversation && &c.plugin == plugin);
        match (calls.next(), calls.next()) {
            (None, _) => Held::NoCall,
            (Some(_), Some(_)) => Held::SeveralCalls,
            (Some(open), None) if open.held.is_some() => Held::AlreadyHeld,
            (Some(open), None) => {
                open.held = Some(hold);
                Held::OnTheCall
            }
        }
    }

    /// Lends `host` to `conversation`'s page: the person pressed **Allow once**.
    pub fn lend(&self, conversation: &ConversationId, host: &str) {
        self.lock()
            .lent
            .entry(conversation.clone())
            .or_default()
            .insert(host.to_owned());
    }

    /// Takes back what was lent to `conversation` once: **Allow once** lasts until the end of
    /// the turn it was given in, no longer. The hosts lent go, and the tabs shared for the turn
    /// ([`super::TabAccess::end_turn`]); what was allowed until restart stays. Called at the end
    /// of a top-level turn only: a nested run shares its caller's conversation and turn.
    pub fn end_turn(&self, conversation: &ConversationId) {
        self.lock().lent.remove(conversation);
        self.tabs.end_turn(conversation);
    }

    /// Forgets what was lent to `conversation`: it was purged, and its id is never used again.
    /// Its access to the person's tabs ends too.
    pub fn forget(&self, conversation: &ConversationId) {
        self.lock().lent.remove(conversation);
        self.tabs.end_conversation(conversation);
    }

    /// The hosts lent to `conversation`.
    pub fn lent(&self, conversation: &ConversationId) -> Vec<String> {
        self.lock()
            .lent
            .get(conversation)
            .map(|hosts| hosts.iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// A plugin tool call under way: the `open` held while it runs is kept for it.
#[derive(Debug)]
pub struct HoldTicket<'a> {
    desk: &'a OriginDesk,
    key: u64,
}

impl HoldTicket<'_> {
    /// The `open` held during this call, taken.
    pub fn take(&self) -> Option<OriginHold> {
        let mut state = self.desk.lock();
        let open = state.calls.iter_mut().find(|c| c.key == self.key)?;
        open.held.take()
    }
}

impl Drop for HoldTicket<'_> {
    fn drop(&mut self) {
        self.desk.lock().calls.retain(|c| c.key != self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(n: &str) -> ConversationId {
        ConversationId::parse(&format!("c_01ARZ3NDEKTSV4RRFFQ69G5FA{n}")).unwrap()
    }

    fn hold(host: &str) -> OriginHold {
        OriginHold {
            host: host.into(),
            url: format!("https://{host}/"),
        }
    }

    #[test]
    fn a_hold_goes_to_the_call_of_its_conversation_and_plugin() {
        let desk = OriginDesk::default();
        let browser = PluginId::parse("browser").unwrap();
        let a = desk.begin(&conv("V"), &browser);
        let b = desk.begin(&conv("W"), &browser);
        assert_eq!(
            desk.hold(&conv("W"), &browser, hold("b.org")),
            Held::OnTheCall
        );
        assert_eq!(
            desk.hold(&conv("W"), &browser, hold("c.org")),
            Held::AlreadyHeld,
            "one hold a call"
        );
        assert_eq!(desk.hold(&conv("X"), &browser, hold("c.org")), Held::NoCall);
        assert_eq!(a.take(), None);
        assert_eq!(b.take(), Some(hold("b.org")));
        assert_eq!(b.take(), None, "taken once");
        drop(a);
        assert_eq!(
            desk.hold(&conv("V"), &browser, hold("a.org")),
            Held::NoCall,
            "closed"
        );
    }

    #[test]
    fn two_calls_of_a_plugin_at_once_hold_nothing_rather_than_guess() {
        let desk = OriginDesk::default();
        let browser = PluginId::parse("browser").unwrap();
        let first = desk.begin(&conv("V"), &browser);
        let second = desk.begin(&conv("V"), &browser);
        // Either call may have made the `open`: neither is held, so neither loses its result.
        assert_eq!(
            desk.hold(&conv("V"), &browser, hold("b.org")),
            Held::SeveralCalls
        );
        assert_eq!(first.take(), None);
        assert_eq!(second.take(), None);
        // Once one has ended, the other's `open` is held on it.
        drop(first);
        assert_eq!(
            desk.hold(&conv("V"), &browser, hold("b.org")),
            Held::OnTheCall
        );
        assert_eq!(second.take(), Some(hold("b.org")));
    }

    #[test]
    fn hosts_lent_stay_with_their_conversation_until_it_is_forgotten() {
        let desk = OriginDesk::default();
        desk.lend(&conv("V"), "docs.stripe.com");
        desk.lend(&conv("V"), "docs.stripe.com");
        desk.lend(&conv("W"), "a.org");
        assert_eq!(desk.lent(&conv("V")), vec!["docs.stripe.com".to_owned()]);
        assert!(desk.lent(&conv("X")).is_empty());
        desk.forget(&conv("V"));
        assert!(desk.lent(&conv("V")).is_empty());
        assert_eq!(desk.lent(&conv("W")), vec!["a.org".to_owned()]);
        assert!(!desk.lock().lent.contains_key(&conv("V")), "nothing kept");
    }

    #[test]
    fn hosts_lent_end_with_the_turn_of_their_conversation_alone() {
        let desk = OriginDesk::default();
        desk.lend(&conv("V"), "docs.stripe.com");
        desk.lend(&conv("W"), "a.org");
        desk.end_turn(&conv("V"));
        assert!(desk.lent(&conv("V")).is_empty());
        assert_eq!(desk.lent(&conv("W")), vec!["a.org".to_owned()]);
    }
}
