//! Runs the tool calls of the last assistant message that have no result yet.
//!
//! A call whose card was answered gets the answer as its result; `papote.ask` without a card
//! shows one and suspends the turn; after a restart, a call with neither card nor result is
//! reported as cut off instead of being run again. A plugin's tool call is raced against Stop;
//! one its manifest marks in `confirm`, or one not yet allowed in the workspace, first waits on
//! the gate's card ([`super::gate`]).

use super::call_agent::AgentEnd;
use super::core_tools::NEEDS_ADDED;
use super::drive::{Flow, Run};
use super::show_file::kept_ties;
use super::signal::{Flag, race};
use super::tool_images::tool_image_ties;
pub(super) use super::tool_step::{ToolStep, plugin_tool, unknown};
use super::{Engine, EngineError};
use crate::ask::{ASK, fallback, parse_ask};
use crate::card::{Card, CardBody};
use crate::conversation::{ConversationState, TurnStatus};
use crate::history::CUT_OFF;
use crate::ids::{AttachmentId, MessageId, ToolCallId};
use crate::link_mcp::LINK_MCP;
use crate::message::{Block, CommandMeta, Message, MessageStatus, Role, ToolFailure, ToolImage};
use crate::plugin::added::PluginGrant;
use crate::propose::PROPOSE_PLUGIN;
use crate::store::ChangeSet;
use serde_json::Value;

/// One tool call to run.
#[derive(Clone, Copy)]
pub(super) struct PendingCall<'a> {
    pub id: &'a ToolCallId,
    pub name: &'a str,
    pub input: &'a Value,
}

/// How [`Engine::run_call`] ended.
pub(super) enum CallEnd {
    /// The result, saved, with the images the tool returned.
    Recorded {
        content: String,
        is_error: bool,
        images: Vec<ToolImage>,
    },
    /// A card waits; the turn is suspended and saved.
    Suspend,
    /// The person stopped the turn during the call.
    Stopped,
    /// A `papote.call_agent` handoff, its result saved: the conversation has another agent.
    HandedOff,
}

/// A call's result, before it is saved with the cards it raised.
pub(super) struct CallResult {
    content: String,
    is_error: bool,
    pub(super) cards: Vec<Card>,
    failure: Option<ToolFailure>,
    images: Vec<ToolImage>,
    /// Attachments kept for a card of the result, tied with it (`papote.show_file`).
    kept: Vec<AttachmentId>,
    command: Option<CommandMeta>,
    /// The step changed the conversation's header (`run.conv`): saved with the result.
    header_changed: bool,
    /// A `papote.call_agent` handoff: the conversation has another agent.
    handed_off: bool,
}

impl CallResult {
    fn new(content: String, is_error: bool, cards: Vec<Card>) -> Self {
        Self {
            content,
            is_error,
            cards,
            failure: None,
            images: Vec::new(),
            kept: Vec::new(),
            command: None,
            header_changed: false,
            handed_off: false,
        }
    }
}

impl Engine {
    /// A plugin call is raced against `stop`: on a stop the call is dropped (the host tells the
    /// plugin it is cancelled) and [`Flow::Stopped`] returned; the caller ends the turn, which
    /// gives that call, and every other call without a result, the result `stopped by the person`.
    pub(super) async fn run_pending_tools(
        &self,
        run: &mut Run,
        stop: &Flag,
    ) -> Result<Flow, EngineError> {
        let Some(a) = run.history.iter().rposition(|m| m.role == Role::Assistant) else {
            return Ok(Flow::Continue);
        };
        let assistant = &run.history[a];
        if assistant.status != MessageStatus::Complete || assistant.turn_id != run.turn.id {
            return self.clear_interrupted(run).await;
        }
        let calls: Vec<(ToolCallId, String, Value)> = assistant
            .tool_calls()
            .map(|(id, name, input)| (id.clone(), name.to_owned(), input.clone()))
            .collect();
        let mut results_at = run
            .history
            .get(a + 1)
            .filter(|m| m.role == Role::Tool)
            .map(|_| a + 1);
        let cards = self.ports.store.cards(&run.conv.id).await?;
        let added = self
            .added_for(run, calls.iter().map(|(_, n, _)| n.as_str()))
            .await?;
        for (id, name, input) in calls {
            if results_at.is_some_and(|i| run.history[i].has_result_for(&id)) {
                continue;
            }
            let call = PendingCall {
                id: &id,
                name: &name,
                input: &input,
            };
            match Box::pin(self.run_call(run, stop, &cards, &added, call, &mut results_at)).await? {
                CallEnd::Recorded { .. } => {}
                CallEnd::Suspend => return Ok(Flow::Suspend),
                CallEnd::Stopped => return Ok(Flow::Stopped),
                // The calls after it run, if they do, as the new agent's.
                CallEnd::HandedOff => return Ok(Flow::HandedOff),
            }
        }
        self.clear_interrupted(run).await
    }

    /// What `papote.propose_plugin` checks against, read only when one of `names` needs it.
    pub(super) async fn added_for<'n>(
        &self,
        run: &Run,
        mut names: impl Iterator<Item = &'n str>,
    ) -> Result<Vec<PluginGrant>, EngineError> {
        match &run.conv.workspace {
            Some(ws) if names.any(|n| NEEDS_ADDED.contains(&n)) => {
                Ok(self.ports.store.added_plugins(ws).await?)
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Runs one call and saves its result in the tool message at `results_at` (made after
    /// the last message when `None`), with the cards it raised; or shows its card and
    /// suspends the turn; or is stopped. Shared by Papote's loop and an outside agent's, which
    /// box it: their own futures, and the stack an unoptimised build gives them, stay small.
    pub(super) async fn run_call(
        &self,
        run: &mut Run,
        stop: &Flag,
        cards: &[Card],
        added: &[PluginGrant],
        call: PendingCall<'_>,
        results_at: &mut Option<usize>,
    ) -> Result<CallEnd, EngineError> {
        self.mark_call_started(run, call.id).await?;
        let step = self.call_tool(run, cards, added, call).await;
        let step = self.unattended_step(run, call, step);
        // Activity: a card the call raises is the agent's request; a finished call is one entry.
        self.log_request(run, call.name, &step);
        let link = matches!(step, ToolStep::Link(_));
        let mut r = match self.settle_step(run, stop, call, step).await? {
            Ok(result) => {
                let done = (result.is_error, result.content.as_str());
                self.log_tool_call(run, (call.name, call.input), done, link);
                self.attended_result(run, result)
            }
            Err(ended) => return Ok(ended),
        };
        let block = Block::ToolResult {
            tool_call_id: call.id.clone(),
            content: r.content.clone(),
            is_error: r.is_error,
            command: r.command,
            failure: r.failure,
            images: r.images.clone(),
        };
        let i = self.results_message(run, results_at);
        run.history[i].blocks.push(block);
        if r.header_changed {
            run.sync_choice();
        }
        let mut retried = false;
        loop {
            let mut ties = tool_image_ties(&r.images, &run.conv.id, &run.history[i].id);
            ties.extend(kept_ties(&r.kept, &run.conv.id, &run.history[i].id));
            let saved = self
                .commit(ChangeSet {
                    messages: vec![run.history[i].clone()],
                    cards: r.cards.clone(),
                    conversations: r
                        .header_changed
                        .then(|| run.conv.clone())
                        .into_iter()
                        .collect(),
                    attachments: ties,
                    ..Default::default()
                })
                .await;
            match saved {
                Ok(()) => break,
                // An image removed since the result was built fails the tie: save the
                // result once more without it, naming it, rather than lose the result.
                Err(e) if !retried && !r.images.is_empty() => {
                    retried = true;
                    let gone = self
                        .drop_vanished_images(&run.conv.id, &mut r.content, &mut r.images)
                        .await;
                    if !gone.unwrap_or(false) {
                        return Err(e);
                    }
                    if let Some(Block::ToolResult {
                        content, images, ..
                    }) = run.history[i].blocks.last_mut()
                    {
                        content.clone_from(&r.content);
                        images.clone_from(&r.images);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        self.publish_message(&run.history[i]);
        if r.header_changed {
            self.publish_header(run).await?;
        }
        for card in &r.cards {
            self.publish_card(card);
        }
        for card in &r.cards {
            self.tell_notified(&run.conv, card).await;
        }
        if r.handed_off {
            return Ok(CallEnd::HandedOff);
        }
        Ok(CallEnd::Recorded {
            content: r.content,
            is_error: r.is_error,
            images: r.images,
        })
    }

    /// Carries `step` out: a plugin call, a command or an agent call is run (the first two
    /// raced against Stop), a card is shown. `Ok` with the call's result to save, or `Err`
    /// with how the call ended without one (a card waits, a stop). Each run is boxed: inline,
    /// its future (18 KB) was in every future up to the turn's, and in their stack frames.
    async fn settle_step(
        &self,
        run: &mut Run,
        stop: &Flag,
        call: PendingCall<'_>,
        step: ToolStep,
    ) -> Result<Result<CallResult, CallEnd>, EngineError> {
        let PendingCall { id, input, .. } = call;
        Ok(Ok(match step {
            ToolStep::Done { content, is_error } => CallResult::new(content, is_error, Vec::new()),
            ToolStep::Pictured { content, images } => CallResult {
                images,
                ..CallResult::new(content, false, Vec::new())
            },
            ToolStep::FailedWith { content, failure } => CallResult {
                failure: Some(failure),
                ..CallResult::new(content, true, Vec::new())
            },
            ToolStep::Shown { content, card } => CallResult::new(content, false, vec![*card]),
            ToolStep::ShownKept {
                content,
                card,
                kept,
            } => CallResult {
                kept,
                ..CallResult::new(content, false, vec![*card])
            },
            ToolStep::Header { content, conv } => {
                run.conv = *conv;
                CallResult {
                    header_changed: true,
                    ..CallResult::new(content, false, Vec::new())
                }
            }
            ToolStep::Plugin { plugin, tool } => {
                let call = Box::pin(self.call_plugin(run, id, &plugin, &tool, input));
                let Some(ended) = race(stop, call).await else {
                    return Ok(Err(CallEnd::Stopped));
                };
                let ended = ended?;
                if let Some(card) = ended.held {
                    self.wait_on(run, *card).await?;
                    return Ok(Err(CallEnd::Suspend));
                }
                let tagged = run.sync_tags_at(|| self.ports.clock.now());
                CallResult {
                    failure: ended.failure,
                    images: ended.images,
                    header_changed: tagged,
                    ..CallResult::new(ended.content, ended.is_error, ended.cards)
                }
            }
            ToolStep::Link(call) => {
                let call = Box::pin(self.call_link(run, *call, input));
                let Some(ended) = race(stop, call).await else {
                    return Ok(Err(CallEnd::Stopped));
                };
                let ended = ended?;
                CallResult {
                    failure: ended.failure,
                    images: ended.images,
                    ..CallResult::new(ended.content, ended.is_error, Vec::new())
                }
            }
            // Dropping the run on a stop kills the process tree.
            ToolStep::Command(plan) => {
                let command = Box::pin(self.run_command(run, id, *plan));
                let Some(ran) = race(stop, command).await else {
                    return Ok(Err(CallEnd::Stopped));
                };
                let ran = ran?;
                CallResult {
                    command: ran.meta,
                    ..CallResult::new(ran.content, ran.is_error, ran.cards)
                }
            }
            // Not raced: the nested run checks Stop itself, and ends its turn when it sees it.
            ToolStep::Agent(plan) => match self.run_agent_call(run, id, *plan).await? {
                AgentEnd::Result { content, is_error } => {
                    CallResult::new(content, is_error, Vec::new())
                }
                AgentEnd::HandedOff { content } => CallResult {
                    handed_off: true,
                    ..CallResult::new(content, false, Vec::new())
                },
                AgentEnd::Suspend => {
                    self.keep_waiting(run).await?;
                    return Ok(Err(CallEnd::Suspend));
                }
                AgentEnd::Stopped => return Ok(Err(CallEnd::Stopped)),
            },
            ToolStep::Show(card) => {
                self.wait_on(run, *card).await?;
                return Ok(Err(CallEnd::Suspend));
            }
            ToolStep::StillWaiting => {
                self.keep_waiting(run).await?;
                return Ok(Err(CallEnd::Suspend));
            }
        }))
    }

    /// The index of the tool message results go in: `results_at`, else a new one pushed at
    /// the end of the history (saved with its first result).
    pub(super) fn results_message(&self, run: &mut Run, results_at: &mut Option<usize>) -> usize {
        if let Some(i) = *results_at {
            return i;
        }
        run.history.push(Message {
            id: MessageId::generate(self.ports.ids.as_ref()),
            conversation_id: run.conv.id.clone(),
            turn_id: run.turn.id.clone(),
            role: Role::Tool,
            status: MessageStatus::Complete,
            created_at: self.ports.clock.now(),
            blocks: Vec::new(),
            prompt_sources: None,
            agent: None,
        });
        run.conv.message_count = run.conv.message_count.saturating_add(1);
        let i = run.history.len() - 1;
        *results_at = Some(i);
        i
    }

    async fn call_tool(
        &self,
        run: &Run,
        cards: &[Card],
        added: &[PluginGrant],
        PendingCall { id, name, input }: PendingCall<'_>,
    ) -> ToolStep {
        // This turn's card only: an agent may reuse a call id in a later turn. The last one: a
        // call held by the origin gate after the manifest's gate has two.
        // Not the `agent-call` card: it reports a call that runs, and answers nothing.
        let card_of_call = cards.iter().rev().find(|k| {
            k.turn_id == run.turn.id
                && k.tool_call_id.as_ref() == Some(id)
                && !matches!(k.body, CardBody::AgentCall(_))
        });
        if let Some(card) = card_of_call {
            return self.answered_call(run, cards, card, id, name, input).await;
        }
        if run.turn.interrupted {
            return ToolStep::error(CUT_OFF);
        }
        // Not offered (file and conversation's changes, read now): named, or unknown.
        // Except `papote.send_message` and `papote.read_conversation` on a conversation the
        // caller started.
        if !crate::tools::offered_to(&run.tool_filter(), name)
            && !self.started_only_call(run, name, input).await
        {
            return self.missing_tool(run, name).await;
        }
        if let Some(step) = self.teacher_tool(run, id, name, input).await {
            return step;
        }
        if let Some(step) = self.core_tool(run, id, name, input, added).await {
            return step;
        }
        if super::command::is_command_tool(name) {
            return self.command_tool(run, cards, id, name, input, false).await;
        }
        match name {
            PROPOSE_PLUGIN => self.propose(run, id, input, added).await,
            LINK_MCP => self.link_mcp(run, id, input).await,
            ASK => self.ask_step(run, id, input),
            // A link's id is never a plugin's added in the same workspace: its tools first.
            other => match self.link_call_step(run, id, other, input).await {
                Some(step) => step,
                None => self.plugin_call_step(run, id, other, input).await,
            },
        }
    }

    /// `papote.ask`: its question card, shown; a malformed question is the call's error.
    fn ask_step(&self, run: &Run, id: &ToolCallId, input: &Value) -> ToolStep {
        match parse_ask(input) {
            Ok(data) => {
                let text = fallback(&data);
                let body = CardBody::Question(data);
                ToolStep::Show(Box::new(self.new_card(
                    &run.turn,
                    Some(id.clone()),
                    body,
                    text,
                )))
            }
            Err(e) => ToolStep::error(e),
        }
    }

    /// A plugin's tool: run, or held first on the gate's card. Any other name is unknown.
    async fn plugin_call_step(
        &self,
        run: &Run,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> ToolStep {
        let Some((plugin, tool)) = plugin_tool(name) else {
            return unknown(name);
        };
        match self.plugin_gate(run, id, &plugin, &tool, input).await {
            Ok(Some(card)) => ToolStep::Show(Box::new(card)),
            Ok(None) => ToolStep::Plugin { plugin, tool },
            Err(refused) => ToolStep::error(refused),
        }
    }

    async fn keep_waiting(&self, run: &mut Run) -> Result<(), EngineError> {
        run.turn.status = TurnStatus::Waiting;
        run.conv.state = ConversationState::NeedsYou;
        run.sync_choice();
        self.commit(ChangeSet {
            turns: vec![run.turn.clone()],
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&run.conv);
        Ok(())
    }

    async fn clear_interrupted(&self, run: &mut Run) -> Result<Flow, EngineError> {
        if run.turn.interrupted {
            run.turn.interrupted = false;
            self.commit(ChangeSet {
                turns: vec![run.turn.clone()],
                ..Default::default()
            })
            .await?;
        }
        Ok(Flow::Continue)
    }
}
