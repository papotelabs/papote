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
use super::signal::{Flag, race};
use super::tool_images::tool_image_ties;
use super::{Engine, EngineError};
use crate::ask::{ASK, fallback, parse_ask};
use crate::card::{CORE_OWNER, Card, CardBody};
use crate::conversation::{Conversation, ConversationState, TurnStatus};
use crate::history::CUT_OFF;
use crate::ids::{MessageId, ToolCallId};
use crate::message::{Block, Message, MessageStatus, Role, ToolFailure, ToolImage};
use crate::plugin::added::PluginGrant;
use crate::plugin::names::PluginId;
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

pub(super) enum ToolStep {
    /// The call's result.
    Done { content: String, is_error: bool },
    /// The call's error result and the cards raised with it, saved together (a program the
    /// core's grant refused).
    Failed { content: String, cards: Vec<Card> },
    /// The call's error result, of a kind the shell acts on (the secret store locked).
    FailedWith {
        content: String,
        failure: ToolFailure,
    },
    /// A plugin's tool: call it through the host.
    Plugin { plugin: PluginId, tool: String },
    /// A command the core checked: run it ([`Engine::run_command`]), raced against Stop.
    Command(Box<super::command::CommandPlan>),
    /// A `papote.call_agent` checked (and confirmed where asked): a nested run or a handoff
    /// ([`Engine::run_agent_call`]).
    Agent(Box<crate::call_agent::CallPlan>),
    /// The call's result and a card that waits for nobody, saved with it.
    Shown { content: String, card: Box<Card> },
    /// The call's result and the conversation's header it changed, saved with it.
    Header {
        content: String,
        conv: Box<Conversation>,
    },
    /// Show this card and wait.
    Show(Box<Card>),
    /// A card is already pending for this call: keep waiting.
    StillWaiting,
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
            match self
                .run_call(run, stop, &cards, &added, call, &mut results_at)
                .await?
            {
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
    /// suspends the turn; or is stopped. Shared by Papote's loop and an outside agent's.
    pub(super) async fn run_call(
        &self,
        run: &mut Run,
        stop: &Flag,
        cards: &[Card],
        added: &[PluginGrant],
        call: PendingCall<'_>,
        results_at: &mut Option<usize>,
    ) -> Result<CallEnd, EngineError> {
        let PendingCall { id, name, input } = call;
        self.mark_call_started(run, id).await?;
        let mut header_changed = false;
        let mut handed_off = false;
        let mut command = None;
        let mut failure = None;
        let mut images = Vec::new();
        let (content, is_error, new_cards) =
            match self.call_tool(run, cards, added, id, name, input).await {
                ToolStep::Done { content, is_error } => (content, is_error, Vec::new()),
                ToolStep::Failed { content, cards } => (content, true, cards),
                ToolStep::FailedWith {
                    content,
                    failure: why,
                } => {
                    failure = Some(why);
                    (content, true, Vec::new())
                }
                ToolStep::Shown { content, card } => (content, false, vec![*card]),
                ToolStep::Header { content, conv } => {
                    run.conv = *conv;
                    header_changed = true;
                    (content, false, Vec::new())
                }
                ToolStep::Plugin { plugin, tool } => {
                    let call = self.call_plugin(run, id, &plugin, &tool, input);
                    match race(stop, call).await {
                        Some(result) => {
                            let ended = result?;
                            if let Some(card) = ended.held {
                                self.wait_on(run, *card).await?;
                                return Ok(CallEnd::Suspend);
                            }
                            failure = ended.failure;
                            images = ended.images;
                            (ended.content, ended.is_error, ended.cards)
                        }
                        None => return Ok(CallEnd::Stopped),
                    }
                }
                // Dropping the run on a stop kills the process tree.
                ToolStep::Command(plan) => match race(stop, self.run_command(run, id, *plan)).await
                {
                    Some(ran) => {
                        let ran = ran?;
                        command = ran.meta;
                        (ran.content, ran.is_error, ran.cards)
                    }
                    None => return Ok(CallEnd::Stopped),
                },
                // Not raced: the nested run checks Stop itself, and ends its turn when it sees it.
                ToolStep::Agent(plan) => match self.run_agent_call(run, stop, id, *plan).await? {
                    AgentEnd::Result { content, is_error } => (content, is_error, Vec::new()),
                    AgentEnd::HandedOff { content } => {
                        handed_off = true;
                        (content, false, Vec::new())
                    }
                    AgentEnd::Suspend => {
                        self.keep_waiting(run).await?;
                        return Ok(CallEnd::Suspend);
                    }
                    AgentEnd::Stopped => return Ok(CallEnd::Stopped),
                },
                ToolStep::Show(card) => {
                    self.wait_on(run, *card).await?;
                    return Ok(CallEnd::Suspend);
                }
                ToolStep::StillWaiting => {
                    self.keep_waiting(run).await?;
                    return Ok(CallEnd::Suspend);
                }
            };
        let block = Block::ToolResult {
            tool_call_id: id.clone(),
            content: content.clone(),
            is_error,
            command,
            failure,
            images: images.clone(),
        };
        let i = self.results_message(run, results_at);
        let ties = tool_image_ties(&images, &run.conv.id, &run.history[i].id);
        run.history[i].blocks.push(block);
        if header_changed {
            run.sync_choice();
        }
        self.commit(ChangeSet {
            messages: vec![run.history[i].clone()],
            cards: new_cards.clone(),
            conversations: header_changed
                .then(|| run.conv.clone())
                .into_iter()
                .collect(),
            attachments: ties,
            ..Default::default()
        })
        .await?;
        self.publish_message(&run.history[i]);
        if header_changed {
            self.publish_conversation(&run.conv);
        }
        for card in &new_cards {
            self.publish_card(card);
        }
        for card in &new_cards {
            self.tell_notified(&run.conv, card).await;
        }
        if handed_off {
            return Ok(CallEnd::HandedOff);
        }
        Ok(CallEnd::Recorded {
            content,
            is_error,
            images,
        })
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
        id: &ToolCallId,
        name: &str,
        input: &Value,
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
        // Not offered to this agent (its file's `tools`/`disallowedTools`): as if unknown.
        if !crate::tools::offered_to(&run.agent.filter, name) {
            return unknown(name);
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
            ASK => self.ask_step(run, id, input),
            other => self.plugin_call_step(run, id, other, input).await,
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
            Some(card) => ToolStep::Show(Box::new(card)),
            None => ToolStep::Plugin { plugin, tool },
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

/// The plugin and bare tool of a dotted plugin tool name (`demo.roll_dice`); `None` for the
/// core's own (`papote.*`) and for a name that is not a plugin's.
pub(super) fn plugin_tool(name: &str) -> Option<(PluginId, String)> {
    let (plugin, tool) = name.split_once('.')?;
    if plugin == CORE_OWNER {
        return None;
    }
    Some((PluginId::parse(plugin).ok()?, tool.to_owned()))
}

pub(super) fn unknown(name: &str) -> ToolStep {
    ToolStep::Done {
        content: format!("unknown tool: {name}"),
        is_error: true,
    }
}

impl ToolStep {
    /// The call's error result.
    pub(super) fn error(content: impl Into<String>) -> Self {
        ToolStep::Done {
            content: content.into(),
            is_error: true,
        }
    }
}
