//! `papote.send_message` ([`crate::send_message`]): the target is checked (another conversation
//! of the caller's workspace, not closed), the call is held on the gate's `confirmation` card
//! whatever the approval level, and once the person confirms every check is made again and
//! the message is delivered as one the person sends is ([`Engine::send_with`]): it starts a
//! turn in an idle conversation, handed to the [`TurnStarter`] to drive, and waits in the queue
//! of one whose turn is in progress ([`super::queue`]). With `wait`, the call then waits for the
//! answer ([`super::send_message_wait`]).
//!
//! The sending turn holds its own conversation only: the target is held for the delivery
//! alone, as for a send of the person's.

use super::drive::Run;
use super::queue::Sent;
use super::send_message_wait::Delivered;
use super::tools::{ToolStep, unknown};
use super::{Engine, EngineError};
use crate::card::CardBody;
use crate::confirm;
use crate::conversation::{Conversation, ConversationState};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::send_message::{
    Outgoing, SELF_REFUSED, SEND_MESSAGE, Sender, TurnStarter, busy, closed, confirmation,
    incoming_text, not_here, parse_send_message, sent_text,
};
use crate::send_message_wait::{NO_TIMER, Target, cycle_refused, wait_text};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

impl Engine {
    /// Drives the turns `papote.send_message` starts in idle conversations with `starter` (the
    /// server spawns [`Engine::drive`]). Without one the tool is neither offered nor served: a
    /// turn saved and never driven would leave its conversation `working` for good.
    pub fn with_turn_starter(mut self, starter: Arc<dyn TurnStarter>) -> Self {
        self.turn_starter = Some(starter);
        self
    }

    /// `papote.send_message` in the workspace `ws`: refused before any card for bad params and
    /// a target the call may not reach, or may not wait on; otherwise always the gate's card,
    /// which shows the target's title, the message and how long the agent waits.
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
        if out.wait {
            if self.timer.is_none() {
                return ToolStep::error(NO_TIMER);
            }
            if let Some(chain) = self.waits.cycle(&run.conv.id, &target.id) {
                return ToolStep::error(cycle_refused(&chain));
            }
        }
        let minutes = self.wait_minutes(run, &out).await;
        let data = confirmation(&target, &out.message, minutes);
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
    /// are made again: the target may have been closed, deleted or moved while the card waited,
    /// and a wait may close a cycle now.
    pub(super) async fn apply_send_message_call(&self, run: &Run, input: &Value) -> ToolStep {
        let (Some(ws), Some(starter)) = (&run.conv.workspace, &self.turn_starter) else {
            return unknown(SEND_MESSAGE);
        };
        let (out, target) = match self.message_target(run, ws, input).await {
            Ok(checked) => checked,
            Err(e) => return ToolStep::error(e),
        };
        let (minutes, timer) = match (self.wait_minutes(run, &out).await, &self.timer) {
            (None, _) => (None, None),
            (Some(_), None) => return ToolStep::error(NO_TIMER),
            (Some(m), Some(timer)) => (Some(m), Some(timer)),
        };
        // Registered before the delivery: the turn it starts may answer with a wait of its own.
        let guard = match minutes {
            Some(_) => match self.waits.begin(&run.conv.id, &target.id) {
                Ok(guard) => Some(guard),
                Err(chain) => return ToolStep::error(cycle_refused(&chain)),
            },
            None => None,
        };
        let from = Sender {
            conversation: &run.conv.id,
            title: &run.conv.title,
            agent: &run.choice.agent,
        };
        let text = incoming_text(&from, &out.message);
        let delivered = match self.send_with(&target.id, &text, &[]).await {
            Ok(Sent::Turn(turn)) => {
                starter.start(turn.clone());
                Delivered::Turn(turn)
            }
            Ok(Sent::Queued(m)) => Delivered::Queued(m),
            // Closed between the check and the delivery.
            Err(EngineError::Ended) => return ToolStep::error(closed(&target.id)),
            Err(EngineError::Busy) => return ToolStep::error(busy(&target.id)),
            Err(e) => return ToolStep::error(format!("the message was not sent: {e}")),
        };
        let (Some(minutes), Some(timer)) = (minutes, timer) else {
            let started = matches!(delivered, Delivered::Turn(_));
            return ToolStep::ok(sent_text(&target, started));
        };
        let sleep = timer.sleep(Duration::from_secs(u64::from(minutes) * 60));
        let end = self
            .wait_answer(run, &target.id, &delivered, sleep, minutes)
            .await;
        drop(guard);
        // Named as it stands now: a title may have come with the turn.
        let now = match self.ports.store.conversation(&target.id).await {
            Ok(Some(conv)) => conv,
            _ => target,
        };
        let (content, is_error) = wait_text(Target::from(&now), &end);
        ToolStep::Done { content, is_error }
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
