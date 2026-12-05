//! A turn on an **outside agent** (Claude Code): the engine hands it segments and builds
//! Papote's record from what they report (wiki: Claude Code provider › Lifecycle).
//!
//! Before each segment the loop does what it does for any provider: the calls of the last
//! answer that have no result (an answered card, a cut-off call) get one, then the per-turn cap
//! is checked. A segment then runs until the agent finishes, fails, or the engine ends it:
//! a card that waits, the cap reached at the end of a step (the last result of that step is
//! held, never sent), or Stop. Ending it is dropping its stream: the adapter kills the process
//! tree. The next segment resumes the agent's session with a note of what it missed.

use super::drive::{Driven, Flow, Run, cap_reached};
use super::outside_prompt::{PromptPlan, new_message, segment_prompt};
use super::signal::{Flag, race};
use super::{Engine, EngineError};
use crate::card::TurnCap;
use crate::ids::MessageId;
use crate::message::{Message, MessageStatus, Role};
use crate::outside::{SegmentRequest, SegmentStream, ToolRequest};
use crate::provider::{Provider, ProviderError, ProviderErrorKind, Usage};
use crate::store::ChangeSet;
use std::collections::VecDeque;
use std::sync::Arc;

/// Added to the instructions on an outside agent: the names it sees Papote's tools under.
const TOOL_NAMES_NOTE: &str = "Papote's tools reach you over MCP under the prefix \
`mcp__papote__`: `papote__ask` is `mcp__papote__papote__ask`, and so for every tool.";

/// How a segment ended.
pub(super) enum SegmentEnd {
    /// The agent finished the turn.
    Done,
    /// The turn waits on a card (a question, `budget-paused`, `turn-failed`), saved.
    Waiting,
    /// The person stopped the turn.
    Stopped,
    /// The session to resume is gone at the agent, before any step ran.
    SessionLost,
    /// A `papote.call_agent` handoff: the agent got its result, the turn goes on with another.
    HandedOff,
}

/// One segment's state while the loop reads it.
pub(super) struct Segment {
    /// Dropping it ends the segment and kills the process.
    pub(super) stream: Box<dyn SegmentStream>,
    /// The model that runs, as the agent named it: the price of each step.
    pub model: String,
    /// The answer of the step being streamed.
    pub(super) msg: Option<Message>,
    /// That step's usage.
    pub(super) usage: Usage,
    /// Calls the agent asked for while a step was open: served once it is whole.
    pub(super) queued: VecDeque<ToolRequest>,
    /// Set at the end of a step that reached the cap: its last result is held.
    pub cap: Option<TurnCap>,
    /// Whether a step started: a lost session is replaced only before any.
    pub(super) stepped: bool,
    /// The next message the agent predicted, kept on the conversation if the turn ends well.
    pub(super) suggestion: Option<String>,
}

impl Engine {
    /// Drives a turn on `provider`, an outside agent, until it ends, waits on a card, or is
    /// stopped. A session the agent lost is replaced once, from Papote's record.
    pub(super) async fn drive_outside(
        &self,
        run: &mut Run,
        provider: Arc<dyn Provider>,
        stop: &Flag,
    ) -> Result<Driven, EngineError> {
        let mut replaced = None;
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
            if let Some(cap) = cap_reached(&run.turn) {
                self.pause(run, cap).await?;
                return Ok(Driven::Ended);
            }
            let notice = replaced.clone();
            match self.segment(run, provider.as_ref(), stop, notice).await? {
                SegmentEnd::Done => {
                    self.complete(run).await?;
                    return Ok(Driven::Ended);
                }
                SegmentEnd::Waiting => return Ok(Driven::Ended),
                SegmentEnd::Stopped => {
                    self.end_stopped_run(run).await?;
                    return Ok(Driven::Ended);
                }
                // The agent got the handoff's result; its segment ends, the new agent's starts.
                SegmentEnd::HandedOff => return Ok(Driven::HandedOff),
                SegmentEnd::SessionLost if replaced.is_none() => {
                    *run.session_mut() = None;
                    replaced = Some(format!(
                        "{} no longer had this conversation; it was continued from Papote's \
                         record",
                        provider.label()
                    ));
                }
                SegmentEnd::SessionLost => {
                    let message = format!(
                        "{} could not resume this conversation, even in a new session",
                        provider.label()
                    );
                    let error = ProviderError::new(ProviderErrorKind::Other, message);
                    self.fail(run, error).await?;
                    return Ok(Driven::Ended);
                }
            }
        }
    }

    /// Starts one segment and reads it to its end.
    async fn segment(
        &self,
        run: &mut Run,
        provider: &dyn Provider,
        stop: &Flag,
        notice: Option<String>,
    ) -> Result<SegmentEnd, EngineError> {
        let Some(agent) = provider.outside() else {
            let message = format!("provider {:?} runs no whole turns", provider.name());
            let error = ProviderError::new(ProviderErrorKind::Other, message);
            self.fail(run, error).await?;
            return Ok(SegmentEnd::Waiting);
        };
        let Some(tools) = self.tools_for(run, stop).await else {
            return Ok(SegmentEnd::Stopped);
        };
        let (session, fresh) = self
            .open_session(run, provider.name(), agent, notice)
            .await?;
        let synced: Option<MessageId> = run.session().and_then(|s| s.synced.clone());
        let plan = PromptPlan {
            turn: &run.turn.id,
            fresh,
            synced: synced.as_ref(),
            notes: self.take_notes(&run.conv.id),
        };
        // The new message's images go beside the prompt; those not sent are named in it.
        // From the latest compaction's summary on, when there is one: a fresh session reads it.
        let mut history = super::compact::compacted_view(&run.history, &run.conv);
        let images = match new_message(&history, &run.turn.id) {
            Some(u) => self.segment_images(&run.choice, &mut history[u]).await?,
            None => Vec::new(),
        };
        let prompt = segment_prompt(&history, &plan);
        let request = SegmentRequest {
            run: run.turn.id.clone(),
            conversation: run.conv.id.clone(),
            model: run.choice.model.clone(),
            effort: self.effort_sent(&run.choice),
            system: format!(
                "{}\n\n{TOOL_NAMES_NOTE}",
                self.system_prompt_for(run).await?
            ),
            prompt,
            images,
            session,
            working_folder: self.folder_of(run).await?,
            tools,
            budget_micros: run
                .turn
                .cost_allowance_micros
                .saturating_sub(run.turn.cost_micros),
            limits: self.segment_limits(&run.conv).await?,
        };
        let stream = match race(stop, agent.start(request)).await {
            None => return Ok(SegmentEnd::Stopped),
            Some(Err(e)) => {
                self.fail(run, e).await?;
                return Ok(SegmentEnd::Waiting);
            }
            Some(Ok(stream)) => stream,
        };
        let model = run
            .session()
            .and_then(|s| s.model.clone())
            .unwrap_or_else(|| run.choice.model.clone());
        let mut seg = Segment {
            stream,
            model,
            msg: None,
            usage: Usage::default(),
            queued: VecDeque::new(),
            cap: None,
            stepped: false,
            suggestion: None,
        };
        self.read_segment(run, &mut seg, provider, stop).await
    }

    /// A new step: counted, and its answer saved as `streaming`.
    pub(super) async fn open_step(
        &self,
        run: &mut Run,
        seg: &mut Segment,
    ) -> Result<(), EngineError> {
        run.turn.steps += 1;
        seg.stepped = true;
        seg.usage = Usage::default();
        let msg = Message {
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
        seg.msg = Some(msg);
        Ok(())
    }

    /// Ends the open step and serves the calls the agent asked for while it was open. Returns
    /// how the segment ends when one of them ends it (a card, a stop, the cap).
    pub(super) async fn close_step(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
        stop: &Flag,
    ) -> Result<Option<SegmentEnd>, EngineError> {
        self.end_step(run, seg, provider).await?;
        while let Some(request) = seg.queued.pop_front() {
            if let Some(end) = self.serve_call(run, seg, request, stop).await? {
                return Ok(Some(end));
            }
        }
        Ok(None)
    }

    /// The step's answer is whole: its cost is counted, it is saved, and the cap is checked
    /// when it asked for tools. Nothing when no step is open.
    pub(super) async fn end_step(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
    ) -> Result<(), EngineError> {
        self.count_step(run, seg, provider);
        let Some(mut msg) = seg.msg.take() else {
            return Ok(());
        };
        msg.status = MessageStatus::Complete;
        let has_calls = msg.tool_calls().next().is_some();
        self.keep_step(run, msg).await?;
        if has_calls {
            seg.cap = cap_reached(&run.turn);
        }
        Ok(())
    }

    /// A failure cut the step off: its answer keeps no text, as after a stop or a restart.
    pub(super) async fn cut_step(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
    ) -> Result<(), EngineError> {
        self.count_step(run, seg, provider);
        let Some(mut msg) = seg.msg.take() else {
            return Ok(());
        };
        msg.status = MessageStatus::Interrupted;
        msg.blocks.clear();
        self.keep_step(run, msg).await
    }

    /// Saves a step's answer with the turn and the header, publishes it, adds it to the run.
    async fn keep_step(&self, run: &mut Run, msg: Message) -> Result<(), EngineError> {
        run.history.push(msg.clone());
        self.mark_synced(run);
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
        Ok(())
    }

    /// Adds the open step's usage, at the price of the model that ran, to the turn and the
    /// conversation; once (the usage is then cleared).
    pub(super) fn count_step(&self, run: &mut Run, seg: &mut Segment, provider: &dyn Provider) {
        let usage = std::mem::take(&mut seg.usage);
        let cost = provider.price(&seg.model).cost_micros(&usage);
        run.turn.cost_micros = run.turn.cost_micros.saturating_add(cost);
        run.conv.cost_micros = run.conv.cost_micros.saturating_add(cost);
        let context = usage.context_tokens();
        if context > 0 {
            run.conv.context_tokens = Some(context);
        }
        run.conv.updated_at = self.ports.clock.now();
    }
}
