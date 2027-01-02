//! `papote.send_message` ([`crate::send_message`]): the target is checked (another conversation
//! of the caller's workspace, not closed), the call is held on the gate's `confirmation` card
//! at every approval level but one that never asks (where it is sent at once). A conversation
//! the caller started on its level is judged by the act `conversation.child:send` instead
//! ([`super::child_gate`]): sent at once, on the caller's budget pool, where the level allows it.
//! Once the person confirms every check is made again and the message is delivered as one the person sends is ([`Engine::send_with`]): it starts a
//! turn in an idle conversation, handed to the [`TurnStarter`] to drive, and waits in the queue
//! of one whose turn is in progress ([`super::queue`]). With `wait`, the call then waits for the
//! answer ([`super::send_message_wait`]).
//!
//! The sending turn holds its own conversation only: the target is held for the delivery
//! alone, as for a send of the person's.

use super::child_gate::child_refused;
use super::drive::Run;
use super::queue::Sent;
use super::send_message_wait::Delivered;
use super::tools::{ToolStep, unknown};
use super::unasked::{not_asked, tool_act};
use super::{Engine, EngineError};
use crate::card::CardBody;
use crate::confirm;
use crate::conversation::{Conversation, ConversationState};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::State;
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
    /// a target the call may not reach, or may not wait on; otherwise the gate's card, which
    /// shows the target's title, the message and how long the agent waits, or on a level that
    /// never asks the message sent at once.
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
        // A wait that cannot be bounded or would never end is refused before any card or
        // delivery; the delivery checks the cycle again, under the lock that registers it.
        if out.wait {
            if self.timer.is_none() {
                return ToolStep::error(NO_TIMER);
            }
            if let Some(chain) = self.waits.cycle(&run.conv.id, &target.id) {
                return ToolStep::error(cycle_refused(&chain));
            }
        }
        // A conversation this one started, still on the approval level the sender runs under
        // now (the person may have changed either since the start, during this turn too): the
        // level's rule for `conversation.child:send` decides. Allow delivers at once, and the
        // turn it starts draws on the sender's budget pool; Ask holds the message on the card
        // below; Deny refuses it. Any other level could let the message do what the sender's own
        // level would ask about, so that target is judged as any other conversation.
        match self.is_child_here(run, &target).await {
            Ok(true) => match self.child_state(run, "send") {
                State::Allow => return self.deliver_message(run, &out, &target, true).await,
                State::Deny => return ToolStep::error(child_refused("send")),
                State::Ask => {}
            },
            Ok(false) if unasked.is_some() => {
                return not_asked(self.deliver_message(run, &out, &target, false).await);
            }
            Ok(false) => {}
            Err(e) => return ToolStep::error(e),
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
    /// and a wait may close a cycle now. A message to a conversation the caller started is
    /// refused when a Deny of `conversation.child:send` came while the card waited, and its turn
    /// draws on the caller's budget pool, as when the level allows it at once.
    pub(super) async fn apply_send_message_call(&self, run: &Run, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return unknown(SEND_MESSAGE);
        };
        let (out, target) = match self.message_target(run, ws, input).await {
            Ok(checked) => checked,
            Err(e) => return ToolStep::error(e),
        };
        let child = match self.is_child_here(run, &target).await {
            Ok(child) => child,
            Err(e) => return ToolStep::error(e),
        };
        if child && self.child_state(run, "send") == State::Deny {
            return ToolStep::error(format!(
                "{} any more (denied while the card waited)",
                child_refused("send")
            ));
        }
        self.deliver_message(run, &out, &target, child).await
    }

    /// Delivers `out` to `target` as one the person sends is, then with `wait` waits for its
    /// answer. `pooled`: the target is a conversation the caller started, so a turn the message
    /// starts there draws on the caller's budget pool ([`Engine::pool_of`]); any other target's
    /// turn has its own cap.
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
        let (minutes, timer) = match (self.wait_minutes(run, out).await, &self.timer) {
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
        // A wait on a conversation the caller started hears of its change from the answer: the
        // notice of that change is held back until the wait is over ([`super::child_notice`]).
        let waiting = minutes.map(|_| self.child_notes.begin_wait(&run.conv.id, &target.id));
        let from = Sender {
            conversation: &run.conv.id,
            title: &run.conv.title,
            agent: &run.choice.agent,
        };
        let text = incoming_text(&from, &out.message);
        let pool = if pooled {
            match self.pool_of(run).await {
                Ok(pool) => Some(pool),
                Err(e) => return ToolStep::error(e.to_string()),
            }
        } else {
            None
        };
        // An agent's message: a conversation it reaches stays within its bound, even unsent.
        let by = crate::tool_bound::SentBy::Agent;
        let sent = self.send_from(&target.id, &text, by, pool.as_ref()).await;
        let delivered = match sent {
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
            return ToolStep::ok(sent_text(target, started));
        };
        let sleep = timer.sleep(Duration::from_secs(u64::from(minutes) * 60));
        let end = self
            .wait_answer(run, &target.id, &delivered, sleep, minutes)
            .await;
        drop(guard);
        // Named as it stands now: a title may have come with the turn.
        let now = match self.ports.store.conversation(&target.id).await {
            Ok(Some(conv)) => conv,
            _ => target.clone(),
        };
        self.child_notes.report(&run.conv.id, &target.id, now.state);
        if let Some(waiting) = waiting {
            self.finish_wait(waiting).await;
        }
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
