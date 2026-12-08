//! `papote.call_agent` in the engine (wiki: Core tools and cards › `papote.call_agent`).
//!
//! - **`new`** creates the conversation at once, the task waiting in it as its next message.
//! - **`handoff`** switches the conversation's agent as the chip would (the new agent's model
//!   and effort, except what the person set), then the loop starts over on the same turn with
//!   the new agent ([`super::drive::Driven::HandedOff`]).
//! - **`nested`** runs the called agent in a turn of its own, inside the caller's call: same
//!   loop, its own history (the task alone), its tools bounded by the caller's. When it waits
//!   on a card its callers wait too; the answer resumes the top turn, whose pending call finds
//!   the nested turn and drives it on. Stop ends it with its callers; a restart cuts it off and
//!   its caller's call gets the cut-off result.
//!
//! `nested` and `handoff` wait on the gate's card first unless the conversation never asks.

use super::drive::Run;
use super::signal::Flag;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::call_agent::{self, CallPlan, MAX_DEPTH, Mode};
use crate::card::CardBody;
use crate::choice::ChoicePatch;
use crate::confirm;
use crate::conversation::{ConversationState, Turn, TurnParent, TurnStatus, usd_to_micros};
use crate::ids::{ConversationId, MessageId, RunId, ToolCallId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::notify::{self, NotificationData};
use crate::permission_items::State;
use crate::store::ChangeSet;
use serde_json::Value;
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;

/// How a `nested` or `handoff` call ended, for [`Engine::run_call`].
pub(super) enum AgentEnd {
    /// The call's result.
    Result { content: String, is_error: bool },
    /// The nested run waits on a card: the caller waits too.
    Suspend,
    /// The person stopped it (or the server is stopping).
    Stopped,
    /// The conversation has its new agent; the result is what it reads first.
    HandedOff { content: String },
}

/// [`Engine::run_agent_call`]'s future: boxed, as a nested run's calls can call again.
type AgentCall<'a> = Pin<Box<dyn Future<Output = Result<AgentEnd, EngineError>> + Send + 'a>>;

fn failed(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: true,
    }
}

impl Engine {
    /// The call as the model made it: checked, then `new` done at once, the others held on the
    /// gate's card or run ([`ToolStep::Agent`]).
    pub(super) async fn call_agent_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let plan = match call_agent::parse_call(input) {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        // Already under way (resumed after a card inside it): on, whatever the mode says now.
        // Only for the call that started it: a reused id naming another agent or mode is not
        // let past the gate under that run.
        match self.nested_of(run, id).await {
            Ok(Some(turn)) => {
                let same = plan.mode == Mode::Nested
                    && turn.parent.as_ref().is_some_and(|p| p.agent == plan.agent);
                return if same {
                    ToolStep::Agent(Box::new(plan))
                } else {
                    failed(super::call_answer::reused_id(id))
                };
            }
            Ok(None) => {}
            Err(e) => return failed(e.to_string()),
        }
        if let Err(e) = self.check_call(run, &plan).await {
            return failed(e);
        }
        match plan.mode {
            Mode::New => match self.prepare_conversation(run, &plan).await {
                Ok((content, data)) => {
                    // Not `papote.notify`: no rate limit, the card only points at the result.
                    let text = notify::fallback(&data);
                    let mut card = self.new_card(
                        &run.turn,
                        Some(id.clone()),
                        CardBody::Notification(data),
                        text,
                    );
                    card.status = None;
                    ToolStep::Shown {
                        content,
                        card: Box::new(card),
                    }
                }
                Err(e) => failed(e.to_string()),
            },
            _ => match self.call_verdict(run, &plan) {
                State::Deny => failed(format!(
                    "refused by the agent's approval level: calling {} is not allowed here",
                    plan.agent
                )),
                State::Ask => {
                    let data = call_agent::confirmation(&plan);
                    let text = confirm::fallback(&data);
                    let body = CardBody::Confirmation(data);
                    ToolStep::Show(Box::new(self.new_card(
                        &run.turn,
                        Some(id.clone()),
                        body,
                        text,
                    )))
                }
                State::Allow => ToolStep::Agent(Box::new(plan)),
            },
        }
    }

    /// What the level says of the call: `agent.call:nested:<agent>` or `agent.call:handoff:<agent>`.
    fn call_verdict(&self, run: &Run, plan: &CallPlan) -> State {
        let way = match plan.mode {
            Mode::Handoff => "handoff",
            _ => "nested",
        };
        self.judge(run, &format!("agent.call:{way}:{}", plan.agent))
            .state
    }

    /// Why the call cannot run, if it cannot: an agent not loaded here, a handoff by a called
    /// agent or to the agent already running, a nested run too deep.
    async fn check_call(&self, run: &Run, plan: &CallPlan) -> Result<(), String> {
        let Some(slug) = &run.conv.workspace else {
            return Err(format!("unknown tool: {}", call_agent::CALL_AGENT));
        };
        let known = self
            .loaded_agent(slug, &plan.agent)
            .await
            .map_err(|e| e.to_string())?;
        if known.is_none() && plan.agent != crate::choice::ASSISTANT {
            return Err(format!(
                "unknown agent: {} (papote__list_agents lists this workspace's agents)",
                plan.agent
            ));
        }
        match plan.mode {
            Mode::Handoff if run.turn.is_nested() => Err(
                "a called agent cannot hand off: answer the agent that called you, which can"
                    .into(),
            ),
            Mode::Handoff if plan.agent == run.choice.agent => Err(format!(
                "you are already {}: nothing to hand over",
                plan.agent
            )),
            Mode::Nested
                if self.depth_of(&run.turn).await.map_err(|e| e.to_string())? >= MAX_DEPTH =>
            {
                Err(format!("too deep: calls nest at most {MAX_DEPTH} deep"))
            }
            _ => Ok(()),
        }
    }

    /// How many calls up `turn` is: 0 for a turn of the person's message.
    async fn depth_of(&self, turn: &Turn) -> Result<usize, EngineError> {
        let mut depth = 0;
        let mut up = turn.parent.as_ref().map(|p| p.turn.clone());
        while let Some(id) = up {
            depth += 1;
            up = self.turn(&id).await?.parent.map(|p| p.turn);
        }
        Ok(depth)
    }

    /// `new`: the conversation, with the called agent and the task as its next message, unsent.
    async fn prepare_conversation(
        &self,
        run: &Run,
        plan: &CallPlan,
    ) -> Result<(String, NotificationData), EngineError> {
        let slug = run.conv.workspace.clone().ok_or_else(|| {
            EngineError::Invalid("a conversation outside any workspace has no agents".into())
        })?;
        let patch = ChoicePatch {
            agent: Some(plan.agent.clone()),
            ..Default::default()
        };
        let mut conv = self.create_conversation(Some(&slug), &patch).await?;
        conv.title = super::send::title_from(&plan.task);
        conv.next_message = Some(plan.task.clone());
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        let link = format!("/w/{slug}?c={}", conv.id);
        Ok((
            call_agent::prepared_text(&plan.agent, &conv.title, &link),
            call_agent::prepared_notification(&plan.agent, &conv.title, &link),
        ))
    }

    /// Runs a checked (and, where asked, confirmed) `nested` or `handoff` call.
    pub(super) fn run_agent_call<'a>(
        &'a self,
        run: &'a mut Run,
        stop: &'a Flag,
        id: &'a ToolCallId,
        plan: CallPlan,
    ) -> AgentCall<'a> {
        Box::pin(async move {
            match plan.mode {
                Mode::Handoff => self.hand_over(run, &plan).await,
                Mode::Nested => self.run_nested(run, stop, id, &plan).await,
                Mode::New => Ok(AgentEnd::Result {
                    content: "a new conversation runs nothing here".into(),
                    is_error: true,
                }),
            }
        })
    }

    /// The conversation's agent becomes `plan.agent`, with its model and effort as a switch
    /// in the chip gives them; a change the person made during this turn is kept under it.
    /// The turn records the agent it leaves ([`Turn::handed_from`]): the rest of the turn is
    /// bounded by its tools ([`Engine::turn_agent`]).
    async fn hand_over(&self, run: &mut Run, plan: &CallPlan) -> Result<AgentEnd, EngineError> {
        let (agents, options) = self.agent_choices(run.conv.workspace.as_ref()).await?;
        let patch = ChoicePatch {
            agent: Some(plan.agent.clone()),
            ..Default::default()
        };
        let full = self
            .with_agent_choice(&run.conv, &patch, (&agents, &options))
            .await?;
        let from = run.choice.agent.clone();
        let next = options.apply(&run.conv.choice(), &full)?;
        run.conv.set_choice(next);
        run.hand_over_latest(|latest| options.apply(latest, &full));
        run.conv.updated_at = self.ports.clock.now();
        run.turn.handed_from.push(from.clone());
        self.commit(ChangeSet {
            turns: vec![run.turn.clone()],
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&run.conv);
        Ok(AgentEnd::HandedOff {
            content: call_agent::handoff_text(&from, &plan.agent, &plan.task),
        })
    }

    /// `nested`: starts the run, or takes it up where a card left it, and drives it until it
    /// ends or waits.
    async fn run_nested(
        &self,
        run: &mut Run,
        stop: &Flag,
        id: &ToolCallId,
        plan: &CallPlan,
    ) -> Result<AgentEnd, EngineError> {
        let turn = match self.nested_of(run, id).await? {
            // A reused call id: the run under way is another agent's, which this plan's
            // agent must not take up.
            Some(turn) if turn.parent.as_ref().is_some_and(|p| p.agent != plan.agent) => {
                return Ok(AgentEnd::Result {
                    content: super::call_answer::reused_id(id),
                    is_error: true,
                });
            }
            Some(turn) => turn,
            None => self.start_nested(run, id, plan).await?,
        };
        match turn.status {
            TurnStatus::Running => {}
            TurnStatus::Waiting => return Ok(AgentEnd::Suspend),
            TurnStatus::Completed => {
                let history = self.history_of(&run.conv.id, &turn).await?;
                return Ok(completed(&plan.agent, &history));
            }
            TurnStatus::Stopped => {
                return Ok(AgentEnd::Result {
                    content: call_agent::stopped_text(&plan.agent),
                    is_error: true,
                });
            }
        }
        let slug = run.conv.workspace.clone();
        let choice = self.nested_choice(run, &plan.agent).await?;
        let mut agent = self.run_agent(slug.as_ref(), &plan.agent).await?;
        agent.filter = agent.filter.within(run.agent.filter.clone());
        let history = self.history_of(&run.conv.id, &turn).await?;
        let spent = turn.cost_micros;
        let provider = self.ports.providers.get(&choice.provider);
        let level = self.level_for(slug.as_ref(), &choice.approval_mode).await;
        let mut nested = run.nested(turn, history, choice, level, provider, agent);
        self.drive_run(&mut nested, stop).await?;
        // Back in the caller: the conversation's counts as the run left them, its cost in the
        // caller's turn too, so the caller's cap counts it.
        let cost = nested.turn.cost_micros.saturating_sub(spent);
        run.turn.cost_micros = run.turn.cost_micros.saturating_add(cost);
        run.conv = nested.conv.clone();
        if run.conv.state != ConversationState::NeedsYou {
            run.conv.state = ConversationState::Working;
        }
        Ok(match nested.turn.status {
            TurnStatus::Completed => completed(&plan.agent, &nested.history),
            TurnStatus::Waiting => AgentEnd::Suspend,
            // Stopped, or left running for `recover` as the server stops.
            TurnStatus::Stopped | TurnStatus::Running => AgentEnd::Stopped,
        })
    }

    /// The nested run of call `id` of `run`'s turn, if it started.
    async fn nested_of(&self, run: &Run, id: &ToolCallId) -> Result<Option<Turn>, EngineError> {
        Ok(self
            .ports
            .store
            .turns(&run.conv.id)
            .await?
            .into_iter()
            .find(|t| {
                t.parent
                    .as_ref()
                    .is_some_and(|p| p.turn == run.turn.id && &p.tool_call == id)
            }))
    }

    /// Saves a nested run, `running`, with its first message: the task.
    async fn start_nested(
        &self,
        run: &mut Run,
        id: &ToolCallId,
        plan: &CallPlan,
    ) -> Result<Turn, EngineError> {
        let settings = self.settings_of(&run.conv).await?;
        let now = self.ports.clock.now();
        let turn = Turn {
            id: RunId::generate(self.ports.ids.as_ref()),
            conversation_id: run.conv.id.clone(),
            status: TurnStatus::Running,
            steps: 0,
            step_allowance: settings.max_steps_per_turn,
            cost_micros: 0,
            cost_allowance_micros: usd_to_micros(settings.max_cost_per_turn),
            interrupted: false,
            started_at: now,
            ended_at: None,
            parent: Some(TurnParent {
                turn: run.turn.id.clone(),
                tool_call: id.clone(),
                agent: plan.agent.clone(),
                outside_session: None,
            }),
            handed_from: Vec::new(),
        };
        let task = Message {
            id: MessageId::generate(self.ports.ids.as_ref()),
            conversation_id: run.conv.id.clone(),
            turn_id: turn.id.clone(),
            role: Role::User,
            status: MessageStatus::Complete,
            created_at: now,
            blocks: vec![Block::Text {
                text: plan.task.clone(),
            }],
        };
        let card = self.agent_call_card(&run.turn, id, plan, &turn);
        run.conv.message_count = run.conv.message_count.saturating_add(1);
        run.conv.updated_at = now;
        self.commit(ChangeSet {
            turns: vec![turn.clone()],
            messages: vec![task.clone()],
            cards: vec![card.clone()],
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_card(&card);
        self.publish_message(&task);
        self.publish_conversation(&run.conv);
        Ok(turn)
    }

    /// The called agent's PAME: the caller's, switched to it as the chip would switch.
    async fn nested_choice(
        &self,
        run: &Run,
        agent: &str,
    ) -> Result<crate::choice::Choice, EngineError> {
        let (agents, options) = self.agent_choices(run.conv.workspace.as_ref()).await?;
        let patch = ChoicePatch {
            agent: Some(agent.to_owned()),
            ..Default::default()
        };
        let full = self
            .with_agent_choice(&run.conv, &patch, (&agents, &options))
            .await?;
        Ok(options.apply(&run.choice, &full)?)
    }

    /// What a turn's loop reads of the conversation: a nested run, its own messages; any
    /// other turn, the conversation's without those of nested runs. Never a queued message:
    /// one is added to the history only once read ([`Engine::read_queued`]).
    pub(super) async fn history_of(
        &self,
        conv: &ConversationId,
        turn: &Turn,
    ) -> Result<Vec<Message>, EngineError> {
        let messages = self.record_messages(conv).await?;
        if turn.is_nested() {
            return Ok(messages
                .into_iter()
                .filter(|m| m.turn_id == turn.id)
                .collect());
        }
        self.without_nested(conv, messages).await
    }

    /// `messages` less those of the conversation's nested runs.
    pub(super) async fn without_nested(
        &self,
        conv: &ConversationId,
        messages: Vec<Message>,
    ) -> Result<Vec<Message>, EngineError> {
        let nested: HashSet<RunId> = self
            .ports
            .store
            .turns(conv)
            .await?
            .into_iter()
            .filter(Turn::is_nested)
            .map(|t| t.id)
            .collect();
        if nested.is_empty() {
            return Ok(messages);
        }
        Ok(messages
            .into_iter()
            .filter(|m| !nested.contains(&m.turn_id))
            .collect())
    }

    /// The top turn of `turn`'s calls: itself when it is not nested.
    pub(super) async fn top_turn(&self, turn: Turn) -> Result<Turn, EngineError> {
        let mut turn = turn;
        while let Some(parent) = turn.parent.as_ref().map(|p| p.turn.clone()) {
            turn = self.turn(&parent).await?;
        }
        Ok(turn)
    }

    /// The turns above `turn`, nearest first.
    pub(super) async fn callers_of(&self, turn: &Turn) -> Result<Vec<Turn>, EngineError> {
        let mut out = Vec::new();
        let mut up = turn.parent.as_ref().map(|p| p.turn.clone());
        while let Some(id) = up {
            let t = self.turn(&id).await?;
            up = t.parent.as_ref().map(|p| p.turn.clone());
            out.push(t);
        }
        Ok(out)
    }
}

/// The result of a nested run that completed: its last reply's text.
fn completed(agent: &str, history: &[Message]) -> AgentEnd {
    let last = history
        .iter()
        .rev()
        .find(|m| m.role == Role::Assistant && m.status == MessageStatus::Complete)
        .map(|m| {
            m.blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        });
    AgentEnd::Result {
        content: call_agent::completed_text(agent, last.as_deref()),
        is_error: false,
    }
}
