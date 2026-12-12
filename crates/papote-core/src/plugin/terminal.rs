//! The Terminal plugin's core requests (wiki: Terminal plugin, Where the PTY lives; The person's
//! control; Decisions 1 and 3): the `terminal.*` names a plugin granted
//! `permissions.host: ["terminal"]` sends, and the desk where an agent's creation of a session
//! waits for the person when the conversation's approval mode asks.
//!
//! The sessions themselves are `papote-terminal`'s and the requests are answered by the plugin
//! host; what lives here is only what the engine and the host share, with no IO.
//!
//! **The approval mode** (Decision 3, as `papote.run_trimmed` follows it): `ask-every` asks
//! before each agent's creation, `ask-large` before the first of a turn, `important-only` and
//! `never` never. The engine knows the mode and the turn's cards, the host knows that a request
//! is a creation; they meet on one [`CreateDesk`]:
//! - the engine opens a [`CreateTicket`] around each plugin tool call of a conversation, saying
//!   whether a creation in it must ask ([`CreateDesk::begin`]);
//! - the host, answering a `terminal.create` the plugin makes while serving that call, asks the
//!   desk ([`CreateDesk::ask`]): it goes ahead, or the call's ticket takes a [`CreateHold`] and
//!   the request is refused;
//! - when the call returns, the engine takes the hold, drops the plugin's result and holds the
//!   call on the gate's `confirmation` card (tool [`TERMINAL_CREATE`]). Once confirmed, the
//!   call runs again under a ticket that does not ask.

/// The prefix of every request of the family.
pub const TERMINAL_PREFIX: &str = "terminal.";
/// The profiles that exist: the detected shells, the default marked.
pub const TERMINAL_LIST_PROFILES: &str = "terminal.list_profiles";
/// The sessions of the plugin in its workspace, each with what the caller may do with it.
pub const TERMINAL_LIST_SESSIONS: &str = "terminal.list_sessions";
/// Starts a session for the caller. Also the `tool` of the gate's card that holds an agent's
/// creation, which is how the engine finds the turn's confirmed creations.
pub const TERMINAL_CREATE: &str = "terminal.create";
/// Ends a session the caller may close.
pub const TERMINAL_CLOSE: &str = "terminal.close";
/// Names a session, or gives it back its automatic name: the name is the session's, so every
/// caller that lists it sees it. Who may rename is who may close.
pub const TERMINAL_RENAME: &str = "terminal.rename";
/// Types text or named keys into a session, then waits if asked.
pub const TERMINAL_WRITE: &str = "terminal.write";
/// The output of a session: since a cursor, its last lines, or its visible screen.
pub const TERMINAL_READ: &str = "terminal.read";
/// Sets a session's size.
pub const TERMINAL_RESIZE: &str = "terminal.resize";
/// How far the person shares a session with other conversations: the person only.
pub const TERMINAL_SHARE: &str = "terminal.share";
/// The person takes a session over: agents' writes, resizes and closes are refused until
/// [`TERMINAL_RELEASE`] or until the plugin's last view closes.
pub const TERMINAL_HOLD: &str = "terminal.hold";
/// Gives back a session the person took over.
pub const TERMINAL_RELEASE: &str = "terminal.release";
/// The core's notification to a plugin granted `terminal`: its sessions in the workspace changed
/// in number, `{ "v": 1, "running": n, "ended": n }` (sessions whose program runs; those whose
/// program exited and that are not closed yet). Sent right after each start of the plugin, then
/// on each change, a burst merged into its last value: what a status item shows without a
/// caller to ask [`TERMINAL_LIST_SESSIONS`] with.
pub const TERMINAL_SESSIONS_CHANGED: &str = "terminal.sessions_changed";
/// The version of the family a request may name in `"v"`; a request naming another is refused.
pub const TERMINAL_API: u64 = 1;

/// An agent's creation held for the person: what the gate's card shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateHold {
    /// The profile's id (`pwsh`, `wsl:Ubuntu`).
    pub profile: String,
    /// The profile's name, as the new-session menu shows it.
    pub profile_name: String,
    /// The program and its arguments.
    pub argv: Vec<String>,
    /// The folder it would start in.
    pub cwd: String,
}

/// What [`CreateDesk::ask`] answers the host.
pub use super::hold_desk::HoldVerdict as CreateVerdict;

/// The tickets of the plugin tool calls under way whose agent's `terminal.create` may be held,
/// shared by the engine and the plugin host ([`super::hold_desk`]).
pub type CreateDesk = super::hold_desk::HoldDesk<CreateHold>;

/// A plugin tool call under way: the creation held during it is kept for it.
pub type CreateTicket<'a> = super::hold_desk::HoldTicket<'a, CreateHold>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ConversationId;
    use crate::plugin::names::PluginId;

    fn conv(n: &str) -> ConversationId {
        ConversationId::parse(&format!("c_01ARZ3NDEKTSV4RRFFQ69G5FA{n}")).unwrap()
    }

    fn hold(profile: &str) -> CreateHold {
        CreateHold {
            profile: profile.into(),
            profile_name: profile.into(),
            argv: vec![format!("/bin/{profile}")],
            cwd: "/work".into(),
        }
    }

    #[test]
    fn a_call_that_does_not_ask_lets_creations_through() {
        let desk = CreateDesk::default();
        let terminal = PluginId::parse("terminal").unwrap();
        let call = desk.begin(&conv("V"), &terminal, false);
        assert_eq!(
            desk.ask(&conv("V"), &terminal, hold("sh")),
            CreateVerdict::Go
        );
        assert_eq!(call.take(), None);
    }

    #[test]
    fn a_call_that_asks_keeps_its_first_hold() {
        let desk = CreateDesk::default();
        let terminal = PluginId::parse("terminal").unwrap();
        let call = desk.begin(&conv("V"), &terminal, true);
        let held = CreateVerdict::Held;
        assert_eq!(desk.ask(&conv("V"), &terminal, hold("sh")), held);
        assert_eq!(desk.ask(&conv("V"), &terminal, hold("zsh")), held);
        assert_eq!(call.take(), Some(hold("sh")), "the first one");
        assert_eq!(call.take(), None, "taken once");
    }

    #[test]
    fn no_call_of_that_conversation_and_plugin_is_no_call() {
        let desk = CreateDesk::default();
        let terminal = PluginId::parse("terminal").unwrap();
        let other = PluginId::parse("other").unwrap();
        let call = desk.begin(&conv("V"), &terminal, false);
        let no = CreateVerdict::NoCall;
        assert_eq!(desk.ask(&conv("W"), &terminal, hold("sh")), no);
        assert_eq!(desk.ask(&conv("V"), &other, hold("sh")), no);
        drop(call);
        assert_eq!(desk.ask(&conv("V"), &terminal, hold("sh")), no, "closed");
    }
}
