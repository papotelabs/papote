//! The Runner plugin's gate (wiki: Runner plugin, Agent tools): an agent's `run.start`, and its
//! `run.stop` of a run it did not start, follow the conversation's approval mode, as
//! `terminal.create` does ([`super::terminal_gate`]). `ask-every` asks before each call that
//! starts or stops such a run, `ask-large` before the first of a turn, `important-only` and
//! `never` never.
//!
//! The plugin host puts the [`RunHold`] on the call's ticket of the [`RunDesk`] and refuses the
//! request; when the call returns, the engine drops its result and holds it on the gate's
//! `confirmation` card, whose `tool` is [`RUN_START`] or [`RUN_STOP`]. A confirmed card runs
//! the call again under a ticket that does not ask; a declined one ends the call with the
//! person's reason.
//!
//! The card is a courtesy, not the gate: an agent starts a script by name, and only a script
//! the person allowed in the Runner tab starts at all.

use super::drive::Run;
use super::{Engine, EngineError};
use crate::card::{Card, CardBody};
use crate::card_text::{code_block, code_span, cut};
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData, fallback};
use crate::ids::ToolCallId;
use crate::plugin::run::{RUN_START, RUN_STOP, RunAction, RunDesk, RunHold};
use std::sync::Arc;

/// Most characters of the command line shown on the card.
const COMMAND_MAX: usize = 2_000;

impl Engine {
    /// The desk where the plugin host holds an agent's `run.start` or `run.stop` for the
    /// person: hand it to the host's run link, so the host and the engine share it.
    pub fn run_desk(&self) -> Arc<RunDesk> {
        self.runs.clone()
    }

    /// Shares `desk` with the plugin host (the server makes one and gives it to both).
    pub fn with_run_desk(mut self, desk: Arc<RunDesk>) -> Self {
        self.runs = desk;
        self
    }

    /// Whether a run an agent starts (or another's it stops) during call `id` must wait for the
    /// person, by the conversation's approval mode and the run cards of the turn confirmed so
    /// far.
    pub(super) async fn run_asks(&self, run: &Run, id: &ToolCallId) -> Result<bool, EngineError> {
        self.held_call_asks(run, id, is_run_card, "capability:run")
            .await
    }

    /// The gate's card holding call `id`, whose start or stop `hold` describes.
    pub(super) fn run_card(&self, run: &Run, id: &ToolCallId, hold: RunHold) -> Card {
        let script = hold.script.replace(['\n', '\r'], " ");
        let (action, details) = match hold.action {
            RunAction::Start | RunAction::Restart => {
                let folder = match hold.cwd.as_str() {
                    "" => "the workspace folder".to_owned(),
                    cwd => code_span(cwd),
                };
                let restarts = match hold.action {
                    RunAction::Restart => format!(
                        "It first stops the run {} that {} started: its whole process tree \
                         ends.\n",
                        code_span(hold.run.as_deref().unwrap_or_default()),
                        hold.started_by.as_deref().unwrap_or("someone else")
                    ),
                    _ => String::new(),
                };
                let details = format!(
                    "{restarts}{}\nIn {folder}. It runs as you, with your environment: any program and \
                     any file you can reach, and your network outside Papote's proxy. It keeps \
                     running after the turn.",
                    code_block(&hold.argv.join(" "), "", COMMAND_MAX)
                );
                let verb = if hold.action == RunAction::Restart {
                    "Restart"
                } else {
                    "Start"
                };
                (format!("{verb} the script {script}"), details)
            }
            RunAction::Stop => {
                let who = hold.started_by.as_deref().unwrap_or("someone else");
                let details = format!(
                    "The run {} of {}, which {who} started. Its whole process tree ends.",
                    code_span(hold.run.as_deref().unwrap_or_default()),
                    code_span(&hold.script)
                );
                (format!("Stop the script {script}"), details)
            }
        };
        let data = ConfirmationData {
            source: ConfirmSource::Gate,
            action: cut(&action, ACTION_MAX),
            details,
            why: ConfirmWhy::GrantsReach,
            tool: Some(hold.tool().to_owned()),
            host: None,
            first_use: false,
            plugin: None,
            target: None,
            warnings: Vec::new(),
            type_to_confirm: None,
            choices: Vec::new(),
            plans: None,
            account_card: false,
        };
        let text = fallback(&data);
        self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        )
    }
}

/// Whether `card` is the gate's card of a held `run.start` or `run.stop`.
pub(super) fn is_run_card(card: &Card) -> bool {
    matches!(&card.body, CardBody::Confirmation(d)
        if d.source == ConfirmSource::Gate
            && matches!(d.tool.as_deref(), Some(RUN_START | RUN_STOP)))
}
