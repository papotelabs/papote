//! The Terminal plugin's creation gate (wiki: Terminal plugin, The person's control; Decision
//! 3): an agent's `terminal.create` follows the conversation's approval mode, as
//! `papote.run_trimmed` does ([`super::command`]). `ask-every` asks before each call that
//! creates a session, `ask-large` before the first of a turn, `important-only` and `never`
//! never.
//!
//! The engine says, when it opens a plugin call's ticket on the [`CreateDesk`], whether a
//! creation in it must ask; the plugin host puts the [`CreateHold`] on the ticket and refuses
//! the request; when the call returns, the engine drops its result and holds it on the gate's
//! `confirmation` card, whose `tool` is [`TERMINAL_CREATE`]. A confirmed card runs the call
//! again, and that card is what makes the next ticket not ask: this call's for `ask-every`, any
//! of the turn's for `ask-large`. A declined one ends the call with the person's reason.

use super::drive::Run;
use super::gate::gate_answer;
use super::{Engine, EngineError};
use crate::card::{Card, CardBody};
use crate::card_text::{code_block, code_span, cut};
use crate::choice::ApprovalMode;
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData, fallback};
use crate::ids::ToolCallId;
use crate::plugin::terminal::{CreateDesk, CreateHold, TERMINAL_CREATE};
use std::sync::Arc;

/// Most characters of the program line shown on the card.
const PROGRAM_MAX: usize = 2_000;

impl Engine {
    /// The desk where the plugin host holds an agent's `terminal.create` for the person: hand
    /// it to the host's terminal link, so the host and the engine share it.
    pub fn terminal_desk(&self) -> Arc<CreateDesk> {
        self.terminals.clone()
    }

    /// Shares `desk` with the plugin host (the server makes one and gives it to both).
    pub fn with_terminal_desk(mut self, desk: Arc<CreateDesk>) -> Self {
        self.terminals = desk;
        self
    }

    /// Whether a session an agent creates during call `id` must wait for the person, by the
    /// conversation's approval mode and the gate cards of the turn confirmed so far.
    pub(super) async fn terminal_asks(
        &self,
        run: &Run,
        id: &ToolCallId,
    ) -> Result<bool, EngineError> {
        self.held_call_asks(run, id, is_terminal_card).await
    }

    /// Whether a request of the family whose gate cards `is_card` recognises, made during call
    /// `id`, must wait for the person: never under `important-only` and `never`; under
    /// `ask-every` unless this call's card was confirmed; under `ask-large` unless one of the
    /// turn's was.
    pub(super) async fn held_call_asks(
        &self,
        run: &Run,
        id: &ToolCallId,
        is_card: fn(&Card) -> bool,
    ) -> Result<bool, EngineError> {
        let only_this_call = match run.choice.approval_mode {
            ApprovalMode::ImportantOnly | ApprovalMode::Never => return Ok(false),
            ApprovalMode::AskEvery => true,
            ApprovalMode::AskLarge => false,
        };
        let cards = self.ports.store.cards(&run.conv.id).await?;
        let confirmed = cards
            .iter()
            .filter(|k| k.turn_id == run.turn.id && is_card(k))
            .filter(|k| !only_this_call || k.tool_call_id.as_ref() == Some(id))
            .any(|k| gate_answer(k) == Some(Ok(())));
        Ok(!confirmed)
    }

    /// The gate's card holding call `id`, whose creation of the session `hold` describes waits
    /// for the person.
    pub(super) fn terminal_card(&self, run: &Run, id: &ToolCallId, hold: CreateHold) -> Card {
        let action = cut(
            &format!("Open a terminal: {}", hold.profile_name).replace(['\n', '\r'], " "),
            ACTION_MAX,
        );
        let details = format!(
            "{}\nProfile {}, in {}. It runs as you: the agent can type any command into it, \
             run any program and reach any file you can.",
            code_block(&hold.argv.join(" "), "", PROGRAM_MAX),
            code_span(&hold.profile),
            code_span(&hold.cwd)
        );
        let data = ConfirmationData {
            source: ConfirmSource::Gate,
            action,
            details,
            why: ConfirmWhy::GrantsReach,
            tool: Some(TERMINAL_CREATE.to_owned()),
            host: None,
            first_use: false,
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

/// Whether `card` is the gate's card of a held `terminal.create`.
fn is_terminal_card(card: &Card) -> bool {
    matches!(&card.body, CardBody::Confirmation(d)
        if d.source == ConfirmSource::Gate && d.tool.as_deref() == Some(TERMINAL_CREATE))
}
