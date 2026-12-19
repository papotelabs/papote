//! The loop: pending tool calls, then the per-turn cap, then one model call, until the turn
//! ends, waits on a card, or the person stops it (checked before each step and raced against
//! every wait on the provider and on a plugin: its tool list and its tool calls).

use super::core_tools::close_requested;
use super::signal::{Flag, RunSignals, race};
use super::{Engine, EngineError, wire};
use crate::card::{CardBody, TurnCap, TurnFailedData, TurnFailedReason};
use crate::conversation::{ConversationState, Turn, TurnStatus};
use crate::history::llm_history;
use crate::ids::{ConversationId, MessageId, RunId, ToolCallId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::path;
use crate::provider::{
    ModelRequest, ProviderError, ProviderErrorKind, ProviderEvent, ToolSpec, Usage,
};
use crate::store::ChangeSet;
use crate::time::Timestamp;
use crate::tools::dotted_name;
use crate::view::PatchOp;
use std::sync::Arc;

pub(super) use super::run::Run;

pub(super) enum Flow {
    Continue,
    Suspend,
    /// The person stopped the turn during a tool call; the caller ends it.
    Stopped,
    /// A `papote.call_agent` handoff gave the conversation another agent: the loop starts over.
    HandedOff,
}

/// How a run's loop let go.
pub(super) enum Driven {
    /// Completed, waiting on a card, or stopped: as its turn's status says.
    Ended,
    /// Handed over: the conversation has another agent, the turn goes on with it.
    HandedOff,
}

enum StepEnd {
    ToolCalls,
    Done,
    Failed,
    Stopped,
}

impl Engine {
    /// Runs a turn until it ends, waits on a card, or is stopped ([`Engine::stop`]). Does
    /// nothing if the turn is not running. When messages were queued during it and it ended
    /// on the person's turn (one sent as it completed, or a stop with messages waiting), the
    /// next turn, which reads them, is driven too ([`Engine::continue_with_queued`]).
    pub async fn drive(&self, run_id: &RunId) -> Result<(), EngineError> {
        let mut run_id = run_id.clone();
        loop {
            let conv_id = self.turn(&run_id).await?.conversation_id;
            self.drive_one(&run_id, &conv_id).await?;
            match self.continue_with_queued(&conv_id, &run_id).await? {
                Some(next) => run_id = next,
                None => return Ok(()),
            }
        }
    }

    /// [`Engine::drive`] of one turn, holding the conversation until the loop lets go.
    async fn drive_one(&self, run_id: &RunId, conv_id: &ConversationId) -> Result<(), EngineError> {
        let hold = match self.hold_for_run(conv_id, run_id).await {
            // The server is stopping: the turn stays saved running, for `recover`.
            Err(_) if self.closing.is_raised() => return Ok(()),
            held => held?,
        };
        let Some(signals) = hold.signals.clone() else {
            return Err(EngineError::Busy);
        };
        let driven = self.drive_held(run_id, conv_id, signals.clone()).await;
        // Every answer the loop streamed has ended by now, or the loop failed: none is kept.
        self.forget_streaming(conv_id);
        // Still held: a change made after the loop's last save is saved here.
        let settled = self.settle_handed(&signals, conv_id).await;
        driven.and(settled)
    }

    async fn drive_held(
        &self,
        run_id: &RunId,
        conv_id: &ConversationId,
        signals: Arc<RunSignals>,
    ) -> Result<(), EngineError> {
        let stop = &signals.stop;
        // Once more after each handoff: the turn goes on with the conversation's new agent.
        loop {
            let turn = self.turn(run_id).await?;
            if turn.status != TurnStatus::Running {
                return Ok(());
            }
            let conv = self.conversation(conv_id).await?;
            let history = self.history_of(conv_id, &turn).await?;
            let choice = conv.choice();
            // After a handoff, bounded by the agents it left ([`Engine::turn_agent`]).
            let agent = self
                .turn_agent(conv.workspace.as_ref(), &turn, &choice.agent)
                .await?;
            let here = self
                .level_for(conv.workspace.as_ref(), &choice.approval_mode)
                .await;
            let sizes = self.risk_sizes().await;
            let mut run = Run {
                turn,
                agent,
                provider: self.ports.providers.get(&choice.provider),
                here: Arc::new(here),
                sizes,
                choice,
                conv,
                history,
                signals: signals.clone(),
                beside: Arc::default(),
            };
            // What a PAME change made from now on is told it waits against.
            if !run.turn.is_nested() {
                signals.choice.set_running(&run.choice);
            }
            // Before the first turn: the conversation's own working folder, made or found.
            if !self.prepare_working_folder(&mut run, stop).await? {
                return Ok(());
            }
            // The files the person attached, placed in it before the model reads them.
            self.place_files(&run.conv, &run.history).await;
            // The agent file's model that did not come true: a notice line, or the
            // `no-tier-mapped` card (the turn then waits).
            if !self.check_agent_model(&mut run).await? {
                return Ok(());
            }
            // With the nested runs its calls start, each driven beside it ([`super::beside`]).
            match self.drive_with_nested(&mut run, stop).await? {
                Driven::Ended => return Ok(()),
                Driven::HandedOff => {}
            }
        }
    }

    /// Runs `run`'s turn, a person's or a nested run, until it ends, waits on a card, is
    /// stopped or hands over. Called by the turn's driver only ([`super::beside`]): a nested
    /// run its calls start is handed to that driver, never driven from inside this loop.
    pub(super) async fn drive_run(
        &self,
        run: &mut Run,
        stop: &Flag,
    ) -> Result<Driven, EngineError> {
        // An outside agent (Claude Code) runs whole segments of the turn itself.
        if let Some(provider) = run.provider.clone()
            && provider.outside().is_some()
        {
            return self.drive_outside(run, provider, stop).await;
        }
        loop {
            if stop.is_raised() {
                self.end_stopped_run(run).await?;
                return Ok(Driven::Ended);
            }
            match self.run_pending_tools(run, stop).await? {
                Flow::Continue => {}
                Flow::Suspend => return Ok(Driven::Ended),
                Flow::Stopped => {
                    self.end_stopped_run(run).await?;
                    return Ok(Driven::Ended);
                }
                Flow::HandedOff => return Ok(Driven::HandedOff),
            }
            if let Some(cap) = self.cap_of(run).await? {
                self.pause(run, cap).await?;
                return Ok(Driven::Ended);
            }
            // The person's messages queued meanwhile: read now, after the last tool results.
            self.read_queued(run).await?;
            // A model or effort the person chose meanwhile: this model call uses it.
            run.take_switch();
            match self.step(run, stop).await? {
                StepEnd::ToolCalls => {}
                // A message queued while the model answered: the turn goes on with it.
                StepEnd::Done if self.read_queued(run).await? => {}
                StepEnd::Done => {
                    self.complete(run).await?;
                    return Ok(Driven::Ended);
                }
                StepEnd::Failed => return Ok(Driven::Ended),
                StepEnd::Stopped => {
                    self.end_stopped_run(run).await?;
                    return Ok(Driven::Ended);
                }
            }
        }
    }

    /// One model call. On a stop the request is dropped (cancelling it at the provider) and
    /// the step ends at once; the caller ends the turn.
    async fn step(&self, run: &mut Run, stop: &Flag) -> Result<StepEnd, EngineError> {
        run.turn.steps += 1;
        let Some(tools) = self.tools_for(run, stop).await else {
            return Ok(StepEnd::Stopped);
        };
        let Some(provider) = run.provider.clone() else {
            let message = format!("provider {:?} is not configured", run.choice.provider);
            self.fail(
                run,
                ProviderError::new(ProviderErrorKind::Unavailable, message),
            )
            .await?;
            return Ok(StepEnd::Failed);
        };
        // From the latest compaction's summary on, when there is one.
        let links = self.turn_link_ids(run).await;
        let mut messages = llm_history(
            &super::compact::compacted_view(&run.history, &run.conv),
            &links,
        );
        // The answers to `permission-refused` cards since the last step.
        self.add_notes(&run.conv.id, &mut messages);
        let attachments = if self.takes_images(&run.choice) {
            self.load_images(&mut messages).await?
        } else {
            super::tool_images::name_tool_images(&mut messages);
            Default::default()
        };
        let request = ModelRequest {
            model: run.choice.model.clone(),
            system: self.system_prompt_for(run).await?,
            messages,
            tools,
            max_tokens: self.config.max_tokens,
            effort: self.effort_sent(&run.choice),
            attachments,
        };
        let mut stream = match race(stop, provider.stream(&request)).await {
            None => return Ok(StepEnd::Stopped),
            Some(Ok(stream)) => stream,
            Some(Err(e)) => {
                let why = Some(e.to_string());
                self.log_step(run, provider.as_ref(), Usage::default(), why);
                self.fail(run, e).await?;
                return Ok(StepEnd::Failed);
            }
        };
        let mut msg = Message {
            id: MessageId::generate(self.ports.ids.as_ref()),
            conversation_id: run.conv.id.clone(),
            turn_id: run.turn.id.clone(),
            role: Role::Assistant,
            status: MessageStatus::Streaming,
            created_at: self.ports.clock.now(),
            blocks: Vec::new(),
        };
        run.conv.message_count = run.conv.message_count.saturating_add(1);
        self.commit(ChangeSet {
            messages: vec![msg.clone()],
            turns: vec![run.turn.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_message(&msg);
        let mut usage = Usage::default();
        let mut failure = None;
        loop {
            let Some(next) = race(stop, stream.next_event()).await else {
                drop(stream);
                self.add_cost(run, &usage);
                self.log_step(run, provider.as_ref(), usage, None);
                return Ok(StepEnd::Stopped);
            };
            let Some(item) = next else { break };
            match item {
                Ok(ProviderEvent::Usage(u)) => usage = u,
                Ok(ProviderEvent::Finished(_)) => {}
                Ok(event) => self.add_to_message(&mut msg, event, None),
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
        self.add_cost(run, &usage);
        let why = failure.as_ref().map(ToString::to_string);
        self.log_step(run, provider.as_ref(), usage, why);
        if failure.is_some() {
            // A cut-off answer keeps no text, as after a stop or a restart; the `set` below
            // replaces the blocks the shell streamed with none.
            msg.status = MessageStatus::Interrupted;
            msg.blocks.clear();
        } else {
            msg.status = MessageStatus::Complete;
        }
        run.sync_choice();
        self.commit(ChangeSet {
            messages: vec![msg.clone()],
            turns: vec![run.turn.clone()],
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_message(&msg);
        self.publish_conversation(&run.conv);
        let has_calls = msg.tool_calls().next().is_some();
        run.history.push(msg);
        if let Some(e) = failure {
            self.fail(run, e).await?;
            return Ok(StepEnd::Failed);
        }
        Ok(if has_calls {
            StepEnd::ToolCalls
        } else {
            StepEnd::Done
        })
    }

    /// The tools offered to the conversation's next step: those of the place it runs in that
    /// the agent may use, its file with the conversation's changes read now
    /// ([`Engine::tools_split`], which `papote.request_tool` answers from too). `None` when
    /// the person stopped the turn meanwhile.
    pub(super) async fn tools_for(&self, run: &Run, stop: &Flag) -> Option<Vec<ToolSpec>> {
        let (offered, _) = race(stop, self.tools_split(run)).await?;
        Some(offered)
    }

    /// Counts a model call's usage in the turn and the conversation.
    fn add_cost(&self, run: &mut Run, usage: &Usage) {
        let cost = run
            .provider
            .as_ref()
            .map_or(0, |p| p.price(&run.choice.model).cost_micros(usage));
        run.turn.cost_micros = run.turn.cost_micros.saturating_add(cost);
        run.conv.cost_micros = run.conv.cost_micros.saturating_add(cost);
        let context = usage.context_tokens();
        if context > 0 {
            run.conv.context_tokens = Some(context);
        }
        run.conv.updated_at = self.ports.clock.now();
    }

    /// Adds a streamed event to the message and publishes it: `append` for more text in the
    /// same block, `set` for a new or changed block. `call_started` is stamped on a tool call
    /// it adds: `None` in Papote's loop, which stamps a call when it runs it
    /// ([`Engine::mark_call_started`]); now for an outside agent, which runs its calls itself.
    pub(super) fn add_to_message(
        &self,
        msg: &mut Message,
        event: ProviderEvent,
        call_started: Option<Timestamp>,
    ) {
        let id = msg.id.to_string();
        let last = msg.blocks.len().saturating_sub(1);
        let appended = match (&event, msg.blocks.last_mut()) {
            (ProviderEvent::TextDelta(delta), Some(Block::Text { text }))
            | (
                ProviderEvent::ThinkingDelta(delta),
                Some(Block::Thinking {
                    text,
                    signature: None,
                }),
            ) => {
                text.push_str(delta);
                Some(delta.clone())
            }
            (ProviderEvent::ThinkingSignature(sig), Some(Block::Thinking { signature, .. })) => {
                *signature = Some(sig.clone());
                None
            }
            _ => {
                let block = match event {
                    ProviderEvent::TextDelta(text) => Block::Text { text },
                    ProviderEvent::ThinkingDelta(text) => Block::Thinking {
                        text,
                        signature: None,
                    },
                    ProviderEvent::RedactedThinking(data) => Block::RedactedThinking { data },
                    ProviderEvent::ToolCall { id, name, input } => Block::ToolCall {
                        id: ToolCallId(id),
                        name: dotted_name(&name),
                        input,
                        started_at: call_started,
                    },
                    // A signature with no reasoning block, usage and the end add no block.
                    _ => return,
                };
                msg.blocks.push(block);
                let i = msg.blocks.len() - 1;
                let op = PatchOp::set(path!["messages", id, "blocks", i], &msg.blocks[i]);
                self.publish_streamed(msg, op);
                return;
            }
        };
        let op = match appended {
            Some(text) => PatchOp::Append {
                path: path!["messages", id, "blocks", last, "text"],
                text,
            },
            None => PatchOp::set(path!["messages", id, "blocks", last], &msg.blocks[last]),
        };
        self.publish_streamed(msg, op);
    }

    pub(super) async fn complete(&self, run: &mut Run) -> Result<(), EngineError> {
        let now = self.ports.clock.now();
        run.turn.status = TurnStatus::Completed;
        run.turn.ended_at = Some(now);
        // A nested run's end is its caller's to tell: the conversation still works.
        if run.turn.is_nested() {
            run.conv.updated_at = now;
            run.sync_choice();
            return self.complete_nested(run).await;
        }
        let cleared = self.end_mark_clears(&mut run.conv, &run.turn.id, &run.history);
        // An automation's run is over for good: nobody takes a turn in its conversation.
        run.conv.state = if cleared || close_requested(run) || run.turn.unattended {
            ConversationState::Ended
        } else {
            ConversationState::YourTurn
        };
        run.conv.updated_at = now;
        run.sync_choice();
        self.commit(ChangeSet {
            turns: vec![run.turn.clone()],
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        self.end_mark_saved(&run.conv.id, cleared);
        self.publish_conversation(&run.conv);
        self.turn_ended(&run.conv, &run.turn);
        if run.conv.state == ConversationState::Ended {
            self.close_page(&run.conv.id).await;
        }
        if run.conv.state == ConversationState::YourTurn {
            self.tell_turn_finished(&run.conv, &run.history, &run.turn.id)
                .await;
        }
        Ok(())
    }

    /// Raises a `turn-failed` card for a provider failure.
    pub(super) async fn fail(
        &self,
        run: &mut Run,
        error: ProviderError,
    ) -> Result<(), EngineError> {
        let reason = match error.kind {
            ProviderErrorKind::Unavailable => TurnFailedReason::ProviderUnavailable,
            ProviderErrorKind::RateLimit => TurnFailedReason::RateLimit,
            ProviderErrorKind::ContextFull => TurnFailedReason::ContextFull,
            ProviderErrorKind::Authentication => TurnFailedReason::Authentication,
            ProviderErrorKind::Other => TurnFailedReason::Other,
        };
        let fallback = format!("Turn failed: {}. {}", wire(&reason), error.message);
        let data = TurnFailedData {
            reason,
            provider: run.choice.provider.clone(),
            model: run.choice.model.clone(),
            message: error.message,
            retry_after_seconds: error.retry_after_seconds,
        };
        let card = self.new_card(&run.turn, None, CardBody::TurnFailed(data), fallback);
        self.wait_on(run, card).await
    }

    /// Suspends the turn on a pending card: card, turn and conversation saved together. An
    /// unattended turn has nobody to wait for: it ends failed, for the card's words.
    pub(super) async fn wait_on(
        &self,
        run: &mut Run,
        card: crate::card::Card,
    ) -> Result<(), EngineError> {
        if run.turn.unattended {
            return self.fail_unattended(run, card.fallback).await;
        }
        run.turn.status = TurnStatus::Waiting;
        run.conv.state = ConversationState::NeedsYou;
        run.conv.updated_at = self.ports.clock.now();
        run.sync_choice();
        self.commit(ChangeSet {
            cards: vec![card.clone()],
            turns: vec![run.turn.clone()],
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(&card);
        self.publish_conversation(&run.conv);
        self.tell_needs_you(&run.conv, &card).await;
        Ok(())
    }
}

/// The cap the turn reached, if any; an allowance of 0 is no cap and is never reached.
pub(super) fn cap_reached(turn: &Turn) -> Option<TurnCap> {
    if turn.step_allowance != 0 && turn.steps >= turn.step_allowance {
        Some(TurnCap::Steps)
    } else if turn.cost_allowance_micros != 0 && turn.cost_micros >= turn.cost_allowance_micros {
        Some(TurnCap::Cost)
    } else {
        None
    }
}
