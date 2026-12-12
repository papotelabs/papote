//! The Runner plugin's core requests (wiki: Runner plugin, Where the processes live; Agent
//! tools; Security): the `run.*` names a plugin granted `permissions.host: ["run"]` sends, and
//! what an agent's start or stop held for the person carries.
//!
//! The runs themselves are `papote-runs`' and the requests are answered by the plugin host;
//! what lives here is only what the engine and the host share, with no IO.
//!
//! **The approval mode**, as `terminal.create` follows it ([`super::terminal`]): an agent's
//! `run.start`, and its `run.stop` of a run another conversation or the person started, ask
//! under `ask-every` each time, under `ask-large` the first of a turn, and never under
//! `important-only` or `never`. They meet the engine on a [`RunDesk`]
//! ([`super::hold_desk`]); the held call waits on the gate's card, whose `tool` is
//! [`RUN_START`] or [`RUN_STOP`].

use super::hold_desk::{HoldDesk, HoldTicket};

/// The prefix of every request of the family.
pub const RUN_PREFIX: &str = "run.";
/// Starts a run of a script, for the caller. Also the `tool` of the gate's card that holds an
/// agent's start.
pub const RUN_START: &str = "run.start";
/// Stops a run, ending its whole process tree. Also the `tool` of the gate's card that holds an
/// agent's stop of a run it did not start.
pub const RUN_STOP: &str = "run.stop";
/// The runs of the plugin in its workspace, live and recently ended.
pub const RUN_LIST: &str = "run.list";
/// A run's log since a cursor, with its record.
pub const RUN_READ: &str = "run.read";
/// Drops an ended run from the table, once the plugin has stored its log. Not held: it ends
/// nothing.
pub const RUN_FORGET: &str = "run.forget";
/// The version of the family a request may name in `"v"`; a request naming another is refused.
pub const RUN_API: u64 = 1;

/// What an agent's held request would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunAction {
    /// Start a run of the script.
    Start,
    /// Stop a run the conversation did not start.
    Stop,
    /// Stop the script's live run and start it again: one hold, so the live run keeps running
    /// until the person allows it. Carded as `run.start`, the request it holds.
    Restart,
}

/// An agent's start or stop held for the person: what the gate's card shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunHold {
    /// Start, stop or restart.
    pub action: RunAction,
    /// The script's name.
    pub script: String,
    /// A start's or restart's program and arguments, as they would be passed; empty for a stop.
    pub argv: Vec<String>,
    /// A start's folder, relative to the workspace (empty: the workspace itself); empty for a
    /// stop.
    pub cwd: String,
    /// A stop's or restart's run id (the live run); `None` for a start.
    pub run: Option<String>,
    /// A stop's or restart's "who started the live run", as the card says it ("you", "your
    /// own conversation", "another conversation").
    pub started_by: Option<String>,
}

impl RunHold {
    /// The gate card's `tool`: [`RUN_START`] or [`RUN_STOP`].
    pub fn tool(&self) -> &'static str {
        match self.action {
            RunAction::Start | RunAction::Restart => RUN_START,
            RunAction::Stop => RUN_STOP,
        }
    }
}

/// The tickets of the plugin tool calls under way whose agent's `run.start` or `run.stop` may
/// be held, shared by the engine and the plugin host.
pub type RunDesk = HoldDesk<RunHold>;

/// A plugin tool call under way: the run request held during it is kept for it.
pub type RunTicket<'a> = HoldTicket<'a, RunHold>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ConversationId;
    use crate::plugin::hold_desk::HoldVerdict;
    use crate::plugin::names::PluginId;

    fn conv() -> ConversationId {
        ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap_or_else(|e| panic!("{e}"))
    }

    fn start(script: &str) -> RunHold {
        RunHold {
            action: RunAction::Start,
            script: script.into(),
            argv: vec!["pnpm".into(), "dev".into()],
            cwd: "web".into(),
            run: None,
            started_by: None,
        }
    }

    #[test]
    fn a_start_held_on_a_call_that_asks_is_kept_for_it() {
        let desk = RunDesk::default();
        let runner = PluginId::parse("runner").unwrap_or_else(|e| panic!("{e}"));
        let call = desk.begin(&conv(), &runner, true);
        assert_eq!(desk.ask(&conv(), &runner, start("dev")), HoldVerdict::Held);
        assert_eq!(desk.ask(&conv(), &runner, start("test")), HoldVerdict::Held);
        let held = call.take();
        assert_eq!(held.as_ref().map(RunHold::tool), Some(RUN_START));
        assert_eq!(held.map(|h| h.script), Some("dev".into()), "the first");
    }

    #[test]
    fn a_call_that_does_not_ask_lets_runs_through_and_none_is_no_call() {
        let desk = RunDesk::default();
        let runner = PluginId::parse("runner").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            desk.ask(&conv(), &runner, start("dev")),
            HoldVerdict::NoCall
        );
        let call = desk.begin(&conv(), &runner, false);
        assert_eq!(desk.ask(&conv(), &runner, start("dev")), HoldVerdict::Go);
        assert_eq!(call.take(), None);
    }

    #[test]
    fn a_restart_is_carded_as_the_start_it_holds() {
        let mut hold = start("dev");
        hold.action = RunAction::Restart;
        assert_eq!(hold.tool(), RUN_START);
    }

    #[test]
    fn a_stop_is_carded_as_run_stop() {
        let mut hold = start("dev");
        hold.action = RunAction::Stop;
        assert_eq!(hold.tool(), RUN_STOP);
    }
}
