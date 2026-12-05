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
//! In memory: a restart forgets what was lent once (a restart also cuts off the calls).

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

/// The holds of the tool calls under way and the hosts lent to each conversation.
#[derive(Debug, Default)]
pub struct OriginDesk {
    state: Mutex<State>,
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

    /// Puts `hold` on the oldest call of `plugin` under way for `conversation` that holds
    /// nothing yet. False when there is none (the call was stopped, or no engine opened one):
    /// the host then refuses the request without asking. The first hold of a call wins; a
    /// second `open` in the same call is refused meanwhile.
    pub fn hold(&self, conversation: &ConversationId, plugin: &PluginId, hold: OriginHold) -> bool {
        let mut state = self.lock();
        let open = state
            .calls
            .iter_mut()
            .find(|c| &c.conversation == conversation && &c.plugin == plugin && c.held.is_none());
        match open {
            Some(open) => {
                open.held = Some(hold);
                true
            }
            None => false,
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
        assert!(desk.hold(&conv("W"), &browser, hold("b.org")));
        assert!(
            !desk.hold(&conv("W"), &browser, hold("c.org")),
            "one hold a call"
        );
        assert!(!desk.hold(&conv("X"), &browser, hold("c.org")), "no call");
        assert_eq!(a.take(), None);
        assert_eq!(b.take(), Some(hold("b.org")));
        assert_eq!(b.take(), None, "taken once");
        drop(a);
        assert!(!desk.hold(&conv("V"), &browser, hold("a.org")), "closed");
    }

    #[test]
    fn hosts_lent_stay_with_their_conversation() {
        let desk = OriginDesk::default();
        desk.lend(&conv("V"), "docs.stripe.com");
        desk.lend(&conv("V"), "docs.stripe.com");
        assert_eq!(desk.lent(&conv("V")), vec!["docs.stripe.com".to_owned()]);
        assert!(desk.lent(&conv("W")).is_empty());
    }
}
