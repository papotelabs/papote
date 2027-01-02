//! `conversation.stop`: the person ends the turn in progress, whatever it is doing.
//!
//! A turn the loop is driving is told to stop and ends at its next await, dropping the
//! provider request in flight. A turn waiting on a card (a question, `budget-paused`,
//! `turn-failed`) or saved but not yet driven is ended here. Either way the end is the same:
//! the streaming answer is marked `stopped` and emptied (partial text is not kept, as after a
//! crash), a tool call left without a result gets one saying the person stopped it, pending
//! cards of the turn expire, the turn is `stopped` and the conversation is back to `your-turn`,
//! all saved in one transaction, then published. `papote.stop_conversation` stops a started
//! conversation the same way ([`Engine::stop_by`]); its direct parent's stop is told to nobody
//! ([`super::child_notice`]).

use super::child_notice::started_parent;
use super::signal::RunSignals;
use super::{Engine, EngineError};
use crate::call_agent::AgentCallEnd;
use crate::card::CardStatus;
use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus};
use crate::history::STOPPED;
use crate::ids::{ConversationId, MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::store::ChangeSet;

impl Engine {
    /// Stops the turn in progress in conversation `id`. Returns the turn stopped, or `None`
    /// when none was in progress (not an error). Returns once the stop is saved and published.
    ///
    /// [`EngineError::Busy`] when another short action on the conversation (a send, a card
    /// answer) holds it at that moment: try again. Of two stops of one driven turn at once,
    /// the first to reach its loop reports the turn and the other `None`: nothing left to stop.
    pub async fn stop(&self, id: &ConversationId) -> Result<Option<RunId>, EngineError> {
        self.stop_by(id, None).await
    }

    /// [`Engine::stop`] made by the conversation `stopper` (`papote.stop_conversation`), or by
    /// the person (`None`). A stop by the direct parent of a started conversation is its own
    /// act: the save of the turn it stops tells it nothing ([`super::child_notice`]), when
    /// this call is the one that stops it.
    pub(super) async fn stop_by(
        &self,
        id: &ConversationId,
        stopper: Option<&ConversationId>,
    ) -> Result<Option<RunId>, EngineError> {
        let conv = self.conversation(id).await?;
        let own = stopper.is_some_and(|s| started_parent(&conv) == Some(s));
        let driven = {
            let map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
            match map.get(id).map(|held| &held.signals) {
                Some(Some(signals)) => Some((signals.clone(), self.raise_stop(id, signals, own))),
                Some(None) => return Err(EngineError::Busy),
                None => None,
            }
        };
        if let Some((signals, first)) = driven {
            return self.stop_driven(id, signals, first).await;
        }
        let _hold = self.hold(id)?;
        let Some(turn) = self.ports.store.open_turn(id).await? else {
            return Ok(None);
        };
        // A nested run's: its top turn is what stops, the nested runs with it.
        let turn = self.top_turn(turn).await?;
        // Waiting on a card, or saved but not yet driven: end it here.
        let conv = self.conversation(id).await?;
        let run = turn.id.clone();
        if own {
            self.child_notes.note_own_stop(id, &run);
        }
        let ended = self.end_stopped(turn, conv).await;
        // Saved, its save took the note; failed, nothing was stopped.
        self.child_notes.drop_own_stop(id, &run);
        ended?;
        Ok(Some(run))
    }

    /// Raises the stop of the turn a loop drives in `id`, under the map of holders; `true`
    /// when this call raised it. An `own` stop (the direct parent's) is noted first, so the
    /// loop cannot save the stopped turn unseen, and only when nobody raised it before.
    fn raise_stop(&self, id: &ConversationId, signals: &RunSignals, own: bool) -> bool {
        if !own || signals.stop.is_raised() {
            return signals.stop.raise();
        }
        self.child_notes.note_own_stop(id, &signals.run);
        let first = signals.stop.raise();
        if !first {
            // Raised meanwhile from outside the map's lock (the shutdown): not this stop's.
            self.child_notes.drop_own_stop(id, &signals.run);
        }
        first
    }

    /// The rest of [`Engine::stop`] for a turn a loop was driving, its stop already raised
    /// (`first`: by this call). Once the loop lets go, only that turn is looked at: a `send`
    /// that got in since started a turn of its own, which this stop must neither end nor be
    /// refused by.
    async fn stop_driven(
        &self,
        id: &ConversationId,
        mut signals: std::sync::Arc<super::signal::RunSignals>,
        first: bool,
    ) -> Result<Option<RunId>, EngineError> {
        let run = signals.run.clone();
        // Ended stopped by the loop or by another stop: this call's if it raised the stop.
        let stopped_here = |status: TurnStatus| first && status == TurnStatus::Stopped;
        loop {
            // The loop ends the turn itself; wait until it lets go of the conversation.
            signals.ended.wait().await;
            let status = self.turn(&run).await?.status;
            if !matches!(status, TurnStatus::Running | TurnStatus::Waiting) {
                // Stopped by the loop, or completed before it saw the stop.
                return Ok(stopped_here(status).then_some(run));
            }
            // The loop finished its step without seeing the stop (it suspended on a card
            // meanwhile): end the turn here. While it is open no `send` can start another, and
            // short actions (a choice, a card answer) are waited out.
            match self.hold_when_free(id, None).await {
                Ok(_hold) => {
                    let turn = self.turn(&run).await?;
                    if !matches!(turn.status, TurnStatus::Running | TurnStatus::Waiting) {
                        // Another stop ended it while this one waited: it reports it.
                        return Ok(None);
                    }
                    let conv = self.conversation(id).await?;
                    self.end_stopped(turn, conv).await?;
                    return Ok(Some(run));
                }
                // Its card was answered meanwhile: a loop drives it again; stop that one.
                Err(Some(next)) if next.run == run => {
                    next.stop.raise();
                    signals = next;
                }
                // Another turn, or the server is stopping: its own end stands.
                Err(_) => {
                    let status = self.turn(&run).await?.status;
                    return Ok(stopped_here(status).then_some(run));
                }
            }
        }
    }

    /// Ends `turn` as stopped by the person. `turn` and `conv` carry the loop's counts (steps,
    /// cost) when it ends a turn it was driving.
    pub(super) async fn end_stopped(
        &self,
        mut turn: Turn,
        mut conv: Conversation,
    ) -> Result<(), EngineError> {
        // Its nested runs still open (waiting on a card, or cut off) end first.
        let open_calls: Vec<Turn> = self
            .ports
            .store
            .turns(&conv.id)
            .await?
            .into_iter()
            .filter(|t| t.parent.as_ref().is_some_and(|p| p.turn == turn.id))
            .filter(|t| matches!(t.status, TurnStatus::Running | TurnStatus::Waiting))
            .collect();
        if !open_calls.is_empty() {
            for nested in open_calls {
                Box::pin(self.end_stopped(nested, conv.clone())).await?;
            }
            // Their results added messages: the count as saved.
            conv.message_count = self.conversation(&conv.id).await?.message_count;
        }
        let now = self.ports.clock.now();
        let saved = self.ports.store.messages(&conv.id).await?;
        // `conversation.end` with a card marked this turn: a folder its call removed is cleared.
        let top = !turn.is_nested();
        // What **Allow once** lent a page for the turn ends with it, driven or waiting.
        if top {
            self.origins.end_turn(&conv.id);
        }
        let cleared = top && self.end_mark_clears(&mut conv, &turn.id, &saved);
        let mut messages: Vec<Message> = saved
            .iter()
            .filter(|m| m.turn_id == turn.id && m.status == MessageStatus::Streaming)
            .cloned()
            .map(|mut m| {
                m.status = MessageStatus::Stopped;
                m.blocks.clear();
                m
            })
            .collect();
        if let Some(results) = self.stopped_results(&saved, &turn) {
            if !saved.iter().any(|m| m.id == results.id) {
                conv.message_count = conv.message_count.saturating_add(1);
            }
            messages.push(results);
        }
        let mut cards: Vec<_> = self
            .ports
            .store
            .cards(&conv.id)
            .await?
            .into_iter()
            .filter(|k| k.turn_id == turn.id && k.status == Some(CardStatus::Pending))
            .map(|mut k| {
                k.status = Some(CardStatus::Expired);
                k.settled_at = Some(now);
                k
            })
            .collect();
        // A nested run stopped: its `agent-call` card says so.
        cards.extend(self.settle_call_card(&turn, AgentCallEnd::Stopped).await?);
        let ended = turn.id.clone();
        turn.status = TurnStatus::Stopped;
        turn.interrupted = false;
        turn.ended_at = Some(now);
        // A nested run's caller says how the conversation stands once it ends. An automation's
        // run is over for good: nobody takes a turn in its conversation.
        if turn.unattended {
            conv.state = ConversationState::Ended;
        } else if !turn.is_nested() {
            conv.state = ConversationState::YourTurn;
        }
        conv.updated_at = now;
        self.commit(ChangeSet {
            messages: messages.clone(),
            cards: cards.clone(),
            turns: vec![turn.clone()],
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        if top {
            self.end_mark_saved(&conv.id, cleared);
        }
        if conv.state == ConversationState::Ended {
            // Its folder may be removed while it is ended: a reopen asks `resolve` again.
            self.forget_folder(&conv.id);
        }
        for m in &messages {
            self.publish_message(m);
        }
        for k in &cards {
            self.publish_card(k);
        }
        self.publish_conversation(&conv);
        self.tell_turn_ended(&conv, &turn);
        for k in &cards {
            self.tell_settled(k).await;
        }
        self.turn_over(&ended);
        // An automation's run is over for good, stopped or failed as when it completes: the
        // page its agent drove is closed.
        if top && turn.unattended {
            self.close_page(&conv.id).await;
        }
        Ok(())
    }

    /// The tool message of the turn's last complete answer, with a "stopped" result for each
    /// of its calls that has none; `None` when every call has its result.
    fn stopped_results(&self, saved: &[Message], turn: &Turn) -> Option<Message> {
        // This turn's own: a nested run's messages may stand between a call and its results,
        // and so may a message the person queued meanwhile, which is not read yet.
        let saved: Vec<&Message> = saved
            .iter()
            .filter(|m| m.turn_id == turn.id && m.status != MessageStatus::Queued)
            .collect();
        let a = saved
            .iter()
            .rposition(|m| m.role == Role::Assistant && m.status == MessageStatus::Complete)?;
        let mut results = match saved.get(a + 1) {
            Some(m) if m.role == Role::Tool => (*m).clone(),
            _ => Message {
                id: MessageId::generate(self.ports.ids.as_ref()),
                conversation_id: turn.conversation_id.clone(),
                turn_id: turn.id.clone(),
                role: Role::Tool,
                status: MessageStatus::Complete,
                created_at: self.ports.clock.now(),
                blocks: Vec::new(),
                prompt_sources: None,
                agent: None,
            },
        };
        let missing: Vec<_> = saved[a]
            .tool_calls()
            .filter(|(id, _, _)| !results.has_result_for(id))
            .map(|(id, _, _)| id.clone())
            .collect();
        if missing.is_empty() {
            return None;
        }
        results
            .blocks
            .extend(missing.into_iter().map(|tool_call_id| Block::ToolResult {
                tool_call_id,
                content: STOPPED.to_owned(),
                is_error: true,
                command: None,
                failure: None,
                images: Vec::new(),
            }));
        Some(results)
    }
}
