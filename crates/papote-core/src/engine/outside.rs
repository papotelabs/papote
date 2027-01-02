//! A turn on an **outside agent** (Claude Code): the engine hands it segments and builds
//! Papote's record from what they report (wiki: Claude Code provider › Lifecycle).
//!
//! Before each segment the loop does what it does for any provider: the calls of the last
//! answer that have no result (an answered card, a cut-off call) get one, then the per-turn cap
//! is checked. A segment then runs until the agent finishes, fails, or the engine ends it:
//! a card that waits, the cap reached at the end of a step (the last result of that step is
//! held, never sent), a handoff, a call that changed its tools or a move into a workspace
//! (their result held the same way), or Stop. Ending it is dropping its stream: the adapter
//! kills the process tree. The next segment resumes the agent's session with a note of what it
//! missed; after a move into a workspace, whose folder the agent then runs in, it opens a new
//! session, read from Papote's record.

use super::drive::{Driven, Run, cap_reached};
use super::model_log::model_use;
use super::outside_prompt::{PromptPlan, new_messages_of, segment_prompt};
use super::place_wait::PlaceWait;
use super::signal::Flag;
use super::{Engine, EngineError};
use crate::card::TurnCap;
use crate::ids::MessageId;
use crate::message::{Message, MessageStatus, Role};
use crate::outside::{SegmentInbox, SegmentRequest, SegmentStream, ToolRequest};
use crate::plugin::activity_model::ModelPurpose;
use crate::prompt_sources::PromptSources;
use crate::prompt_texts::PromptText;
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
    /// A call of the agent changed the tools it is offered at once (`papote.request_tool`
    /// added one, `papote.propose_plugin` added a plugin with no card, a plugin was read or
    /// started again: [`Engine::tools_changed`]): its result is held, as a handoff's, and the
    /// turn goes on in a new segment whose list holds them (a segment's list is fixed when it
    /// starts; an adapter may list the ones added since the session started as tools to load
    /// on demand, to keep the session's prompt cache).
    ToolsChanged,
    /// The agent's `papote.create_workspace` moved the conversation into a workspace: its
    /// result is held the same way, and the turn goes on in a new segment, the workspace's (a
    /// segment's tools, instructions and folder are fixed when it starts), in a new session.
    Moved,
}

/// A result the agent made itself for one of its calls.
pub(super) struct AgentResult {
    pub(super) call_id: crate::ids::ToolCallId,
    pub(super) content: String,
    pub(super) is_error: bool,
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
    /// What the steps counted since the agent last gave its own cost
    /// ([`crate::outside::SegmentEvent::Cost`]), or since the segment started, were estimated
    /// at: the part of the turn's and the conversation's cost its next figure replaces.
    pub(super) estimated: u64,
    /// The agent's own cost came while the step was open, so it holds this step: its usage
    /// adds nothing when the step is counted.
    pub(super) priced: bool,
    /// Calls the agent asked for while a step was open: served once it is whole.
    pub(super) queued: VecDeque<ToolRequest>,
    /// Results the agent made itself while a step was open (it refused a call, a name it does
    /// not list among them): the call is not in the record yet, so they are kept once it is.
    pub(super) agent_results: Vec<AgentResult>,
    /// Set at the end of a step that reached the cap: its last result is held.
    pub cap: Option<TurnCap>,
    /// Whether a step started: a lost session is replaced only before any.
    pub(super) stepped: bool,
    /// The next message the agent predicted, kept on the conversation if the turn ends well.
    pub(super) suggestion: Option<String>,
    /// Where the person's messages queued meanwhile are handed over; `None` when the agent
    /// takes none while it runs.
    pub(super) inbox: Option<Arc<dyn SegmentInbox>>,
    /// The queued messages handed to the inbox and not yet read, in the order handed.
    pub(super) handed: VecDeque<MessageId>,
    /// The count of the run's queue pulse last looked at ([`super::signal::Pulse`]).
    pub(super) seen: u64,
    /// The instructions the segment was started with, put on its first step's answer and
    /// taken then: the agent is given them once per segment.
    pub(super) prompt_sources: Option<PromptSources>,
    /// The texts of those instructions, saved with that first answer and taken then.
    pub(super) prompt_texts: Vec<PromptText>,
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
            if let Some(driven) = self.before_model_call(run, stop).await? {
                return Ok(driven);
            }
            let notice = replaced.clone();
            match self.segment(run, provider.as_ref(), stop, notice).await? {
                // Messages the agent did not read before it finished: the next segment's.
                SegmentEnd::Done if self.read_queued_at_end(run).await? => {}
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
                // The next segment resumes the session with the held result and the new list.
                SegmentEnd::ToolsChanged => {}
                // The next segment opens a new session, which reads the held result from
                // Papote's record: the move dropped Home's ([`super::create_workspace`]).
                SegmentEnd::Moved => {}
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
        // Refused before anything is sent: a CLI that cannot keep no session would keep this one.
        if run.conv.secret && !agent.keeps_no_session() {
            let error = match self.ensure_secret_provider(provider.name()) {
                Err(e) => e.to_string(),
                Ok(()) => "this provider cannot run a secret conversation".to_owned(),
            };
            self.fail(run, ProviderError::new(ProviderErrorKind::Other, error))
                .await?;
            return Ok(SegmentEnd::Waiting);
        }
        let Some(tools) = self.tools_for(run, stop).await else {
            return Ok(SegmentEnd::Stopped);
        };
        let (session, fresh) = self
            .open_session(run, provider.name(), agent, notice)
            .await?;
        // Looked at before the queue is read: a message queued from here on is handed over.
        let seen = run.signals.queued.count();
        // The person's messages queued meanwhile: read now, the start of this segment's prompt.
        self.read_queued(run).await?;
        let synced: Option<MessageId> = run.session().and_then(|s| s.synced.clone());
        // Taken only once the agent has started: a start that fails or is stopped keeps them.
        let (notes, noted) = self.peek_notes(&run.conv.id).unzip();
        let links = self.turn_link_ids(run).await;
        let plan = PromptPlan {
            turn: &run.turn.id,
            fresh,
            synced: synced.as_ref(),
            notes,
            links: &links,
        };
        // The new messages' images go beside the prompt; those not sent are named in it.
        // From the latest compaction's summary on, when there is one: a fresh session reads it.
        let mut history = super::compact::compacted_view(&run.history, &run.conv);
        let mut images = Vec::new();
        for u in new_messages_of(&history, &plan) {
            images.extend(self.segment_images(&run.choice, &mut history[u]).await?);
        }
        let prompt = segment_prompt(&history, &plan);
        let (system, files) = self.system_prompt_for(run, &tools).await?;
        let system = format!("{system}\n\n{TOOL_NAMES_NOTE}");
        let (record, prompt_texts) = files.record(&system);
        let prompt_sources = Some(record);
        let (wait, slot_wait) = PlaceWait::new();
        let request = SegmentRequest {
            run: run.turn.id.clone(),
            conversation: run.conv.id.clone(),
            agent: run.choice.agent.clone(),
            model: run.choice.model.clone(),
            effort: self.effort_sent(&run.choice),
            system,
            prompt,
            images,
            session,
            working_folder: self.folder_of(run).await?,
            tools,
            // An allowance of 0 is no cap. On a plan the allowance is in percent of the
            // window, not dollars: the agent gets no dollar backstop, the engine's check at
            // each step holds the cap.
            budget_micros: (run.turn.cost_allowance_micros != 0 && run.turn.plan_micros.is_none())
                .then(|| {
                    run.turn
                        .cost_allowance_micros
                        .saturating_sub(run.turn.cost_micros)
                }),
            limits: self.segment_limits(&run.conv).await?,
            slot_wait,
            secret: run.conv.secret,
        };
        // A start waiting for a process slot shows the conversation waiting for a place.
        let starting = self.watch_place(&run.conv, &wait, stop, agent.start(request));
        let started = starting.await;
        let stream = match started {
            None => return Ok(SegmentEnd::Stopped),
            Some(Err(e)) => {
                self.fail(run, e).await?;
                return Ok(SegmentEnd::Waiting);
            }
            Some(Ok(stream)) => stream,
        };
        if let Some(sent) = noted {
            self.drop_notes(&run.conv.id, sent);
        }
        let model = run
            .session()
            .and_then(|s| s.model.clone())
            .unwrap_or_else(|| run.choice.model.clone());
        let inbox = stream.inbox();
        let mut seg = Segment {
            stream,
            model,
            msg: None,
            usage: Usage::default(),
            estimated: 0,
            priced: false,
            queued: VecDeque::new(),
            agent_results: Vec::new(),
            cap: None,
            stepped: false,
            suggestion: None,
            inbox,
            handed: VecDeque::new(),
            seen,
            prompt_sources,
            prompt_texts,
        };
        let end = self.read_segment(run, &mut seg, provider, stop).await;
        // Handed but never read: they wait again, for the next segment or turn.
        for id in &seg.handed {
            self.queue.unhand(id);
        }
        end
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
            prompt_sources: seg.prompt_sources.take(),
            agent: Some(run.choice.agent.clone()),
        };
        run.conv.message_count = run.conv.message_count.saturating_add(1);
        self.commit(ChangeSet {
            messages: vec![msg.clone()],
            turns: vec![run.turn.clone()],
            prompt_texts: std::mem::take(&mut seg.prompt_texts),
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

    /// The step's answer is whole: its cost is counted, it is saved with the results the agent
    /// made itself meanwhile, and the cap is checked when it asked for tools. Nothing when no
    /// step is open.
    pub(super) async fn end_step(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
    ) -> Result<(), EngineError> {
        self.count_step(run, seg, provider, None);
        let Some(mut msg) = seg.msg.take() else {
            return Ok(());
        };
        msg.status = MessageStatus::Complete;
        let has_calls = msg.tool_calls().next().is_some();
        self.keep_step(run, msg).await?;
        for AgentResult {
            call_id,
            content,
            is_error,
        } in std::mem::take(&mut seg.agent_results)
        {
            self.record_agent_result(run, &call_id, content, is_error)
                .await?;
        }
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
        failure: &ProviderError,
    ) -> Result<(), EngineError> {
        self.count_step(run, seg, provider, Some(failure.to_string()));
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
    /// conversation; once (the usage is then cleared). An estimate, until the agent gives its
    /// own cost of the same steps ([`Engine::take_agent_cost`]); a step that figure already
    /// holds adds nothing.
    /// A step that was open or used tokens also has its Activity entry (one for each step of
    /// the agent), at the estimate: `failure` is the error that cut it off.
    pub(super) fn count_step(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
        failure: Option<String>,
    ) {
        let usage = std::mem::take(&mut seg.usage);
        let cost = if std::mem::take(&mut seg.priced) {
            0
        } else {
            provider.price(&seg.model).cost_micros(&usage)
        };
        if seg.msg.is_some() || usage != Usage::default() {
            let purpose = ModelPurpose::Turn;
            let used = model_use(provider, &run.conv, purpose, &seg.model, usage);
            self.log_model(&run.conv, used, failure);
        }
        seg.estimated = seg.estimated.saturating_add(cost);
        run.turn.cost_micros = run.turn.cost_micros.saturating_add(cost);
        run.conv.cost_micros = run.conv.cost_micros.saturating_add(cost);
        // The estimate of a turn on a plan is not money: the session keeps it apart.
        if run.turn.plan_micros.is_some()
            && let Some(s) = run.session_mut().as_mut()
        {
            s.plan_cost_micros = s.plan_cost_micros.saturating_add(cost);
        }
        let context = usage.context_tokens();
        if context > 0 {
            run.conv.context_tokens = Some(context);
        }
        run.conv.updated_at = self.ports.clock.now();
    }
}
