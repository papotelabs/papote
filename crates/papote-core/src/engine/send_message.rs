//! `papote.send_message` ([`crate::send_message`]): the target is checked (another conversation
//! of the caller's workspace, not closed), the call is held on the gate's `confirmation` card
//! at every approval level but one that never asks (where it is sent at once) and but for a
//! conversation the caller started on its level (sent at once, on the caller's budget pool),
//! and once the person confirms every check is made again and the message is delivered as one the person sends is ([`Engine::send_with`]): it starts a
//! turn in an idle conversation, handed to the [`TurnStarter`] to drive, and waits in the queue
//! of one whose turn is in progress ([`super::queue`]).
//!
//! The sending turn holds its own conversation only: the target is held for the delivery
//! alone, as for a send of the person's.

use super::drive::Run;
use super::queue::Sent;
use super::tools::{ToolStep, unknown};
use super::unasked::{not_asked, tool_act};
use super::{Engine, EngineError};
use crate::card::CardBody;
use crate::confirm;
use crate::conversation::{Conversation, ConversationState};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::send_message::{
    Outgoing, SELF_REFUSED, SEND_MESSAGE, Sender, TurnStarter, busy, closed, confirmation,
    incoming_text, not_here, parse_send_message, sent_text,
};
use serde_json::Value;
use std::sync::Arc;

impl Engine {
    /// Drives the turns `papote.send_message` starts in idle conversations with `starter` (the
    /// server spawns [`Engine::drive`]). Without one the tool is neither offered nor served: a
    /// turn saved and never driven would leave its conversation `working` for good.
    pub fn with_turn_starter(mut self, starter: Arc<dyn TurnStarter>) -> Self {
        self.turn_starter = Some(starter);
        self
    }

    /// `papote.send_message` in the workspace `ws`: refused before any card for bad params and
    /// a target the call may not reach; otherwise the gate's card, which shows the target's
    /// title and the message, or on a level that never asks the message sent at once.
    pub(super) async fn send_message_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        if self.turn_starter.is_none() {
            return unknown(SEND_MESSAGE);
        }
        let (out, target) = match self.message_target(run, ws, input).await {
            Ok(checked) => checked,
            Err(e) => return ToolStep::error(e),
        };
        // On a level that never asks, a Deny still refuses, a conversation this one started
        // included.
        let unasked = self.unasked(run, &[tool_act(SEND_MESSAGE)]);
        if let Some(Err(refused)) = unasked {
            return ToolStep::error(refused);
        }
        // A conversation this one started, still on the approval level the sender runs under
        // now (the person may have changed either since the start, during this turn too): no
        // card, the message is delivered at once and the turn it starts draws on the sender's
        // budget pool. Any other level could let the message do what the sender's own level
        // would ask about.
        match self.started_by(&run.conv.id, &target).await {
            Ok(true) if target.approval_mode == run.approval_mode() => {
                return self.deliver_message(run, &out, &target, true).await;
            }
            Ok(_) => {}
            Err(e) => return ToolStep::error(e.to_string()),
        }
        if unasked.is_some() {
            return not_asked(self.deliver_message(run, &out, &target, false).await);
        }
        let data = confirmation(&target, &out.message);
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        ToolStep::Show(Box::new(card))
    }

    /// Runs a `papote.send_message` call the person confirmed on the gate's card. The checks
    /// are made again: the target may have been closed, deleted or moved while the card waited.
    pub(super) async fn apply_send_message_call(&self, run: &Run, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return unknown(SEND_MESSAGE);
        };
        let (out, target) = match self.message_target(run, ws, input).await {
            Ok(checked) => checked,
            Err(e) => return ToolStep::error(e),
        };
        self.deliver_message(run, &out, &target, false).await
    }

    /// Delivers `out` to `target` as one the person sends is. `pooled`: the target is a
    /// conversation the caller started, so a turn the message starts there draws on the
    /// caller's budget pool ([`Engine::pool_of`]); any other target's turn has its own cap.
    async fn deliver_message(
        &self,
        run: &Run,
        out: &Outgoing,
        target: &Conversation,
        pooled: bool,
    ) -> ToolStep {
        let Some(starter) = &self.turn_starter else {
            return unknown(SEND_MESSAGE);
        };
        let from = Sender {
            conversation: &run.conv.id,
            title: &run.conv.title,
            agent: &run.choice.agent,
        };
        let text = incoming_text(&from, &out.message);
        let sent = if pooled {
            match self.pool_of(run).await {
                Ok(pool) => self.send_pooled(&target.id, &text, &pool).await,
                Err(e) => return ToolStep::error(e.to_string()),
            }
        } else {
            self.send_with(&target.id, &text, &[]).await
        };
        match sent {
            Ok(Sent::Turn(turn)) => {
                starter.start(turn);
                ToolStep::ok(sent_text(target, true))
            }
            Ok(Sent::Queued(_)) => ToolStep::ok(sent_text(target, false)),
            // Closed between the check and the delivery.
            Err(EngineError::Ended) => ToolStep::error(closed(&target.id)),
            Err(EngineError::Busy) => ToolStep::error(busy(&target.id)),
            Err(e) => ToolStep::error(format!("the message was not sent: {e}")),
        }
    }

    /// The call's parameters and the conversation they name, when the call may reach it: one
    /// of `ws`, other than the caller's, not closed. The error is the call's result text.
    async fn message_target(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<(Outgoing, Conversation), String> {
        let out = parse_send_message(input)?;
        if out.conversation == run.conv.id {
            return Err(SELF_REFUSED.to_owned());
        }
        let found = self
            .ports
            .store
            .conversation(&out.conversation)
            .await
            .map_err(|e| e.to_string())?;
        // Unknown, deleted, of another workspace or outside any: all read as none here.
        let Some(target) = found.filter(|c| c.workspace.as_ref() == Some(ws)) else {
            return Err(not_here(&out.conversation));
        };
        if target.state == ConversationState::Ended {
            return Err(closed(&target.id));
        }
        Ok((out, target))
    }
}
