//! `papote.call_agent` in the engine (wiki: Core tools and cards › `papote.call_agent`).
//!
//! - **`new`** creates the conversation at once, the task waiting in it as its next message
//!   ([`super::call_new`]), within the caller's tools until the person sends it: their first
//!   send lifts that bound, one by an agent keeps it.
//! - **`handoff`** switches the conversation's agent as the chip would (the new agent's model
//!   and effort, except what the person set), then the loop starts over on the same turn with
//!   the new agent ([`super::drive::Driven::HandedOff`]).
//! - **`nested`** runs the called agent in a turn of its own, inside the caller's call: same
//!   loop, its own history (the task alone), its tools bounded by the caller's. When it waits
//!   on a card its callers wait too; the answer resumes the top turn, whose pending call finds
//!   the nested turn and drives it on. Stop ends it with its callers; a restart cuts it off and
//!   its caller's call gets the cut-off result.
//!
//! - **`start`** makes the conversation like `new` and sends the task at once, its turn driven
//!   in the background on the caller's budget pool ([`super::start`]), within the caller's tools
//!   for good.
//!
//! `nested` and `handoff` are judged as `agent.call:<way>:<agent>`: the gate's card, or none
//! where the approval level allows it. `start` is judged as `conversation.child:start` (a
//! conversation the caller will control, [`super::child_gate`]); a Deny of
//! `agent.call:start:<agent>` still refuses it. A `new` conversation is not judged: it runs
//! nothing, and is no child until it is started.
//!
//! In every mode the called agent brings its own model and effort and never an approval level:
//! it gets its caller's, neither stricter nor more lenient, whatever its default names.

use super::call_new::callers_bound;
use super::drive::Run;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::call_agent::{self, CallPlan, MAX_DEPTH, Mode};
use crate::card::CardBody;
use crate::choice::ChoicePatch;
use crate::confirm;
use crate::conversation::Turn;
use crate::ids::{ConversationId, RunId, ToolCallId};
use crate::message::Message;
use crate::notify;
use crate::permission_items::State;
use crate::store::ChangeSet;
use crate::tool_bound::bind_to;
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

/// [`Engine::run_agent_call`]'s future: boxed, so the call's size is not its caller's.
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
                    // The card the person reads names the agent by its label.
                    let label = match self
                        .agent_label(run.conv.workspace.as_ref(), &plan.agent)
                        .await
                    {
                        Ok(label) => label,
                        Err(e) => return failed(e.to_string()),
                    };
                    let data = call_agent::confirmation(&plan, &label);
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
    /// A `start` makes a conversation the caller then controls, so Allow and Ask are the level's
    /// for `conversation.child:start`; a Deny of `agent.call:start:<agent>` still refuses it.
    fn call_verdict(&self, run: &Run, plan: &CallPlan) -> State {
        let way = match plan.mode {
            Mode::Handoff => "handoff",
            Mode::Start => "start",
            _ => "nested",
        };
        let call = self
            .judge(run, &format!("agent.call:{way}:{}", plan.agent))
            .state;
        match (plan.mode, call) {
            (Mode::Start, State::Deny) => State::Deny,
            (Mode::Start, _) => self.child_state(run, "start"),
            _ => call,
        }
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
            Mode::Start if self.turn_starter.is_none() => {
                Err("starting a conversation is not available here: nothing would drive it".into())
            }
            Mode::Start => match self.start_too_deep(run).await {
                Ok(Some(too_deep)) => Err(too_deep),
                Ok(None) => Ok(()),
                Err(e) => Err(e.to_string()),
            },
            _ => Ok(()),
        }
    }

    /// How many calls up `turn` is: 0 for a turn of the person's message.
    pub(super) async fn depth_of(&self, turn: &Turn) -> Result<usize, EngineError> {
        let mut depth = 0;
        let mut up = turn.parent.as_ref().map(|p| p.turn.clone());
        while let Some(id) = up {
            depth += 1;
            up = self.turn(&id).await?.parent.map(|p| p.turn);
        }
        Ok(depth)
    }

    /// Runs a checked (and, where asked, confirmed) `nested` or `handoff` call.
    pub(super) fn run_agent_call<'a>(
        &'a self,
        run: &'a mut Run,
        id: &'a ToolCallId,
        plan: CallPlan,
    ) -> AgentCall<'a> {
        Box::pin(async move {
            match plan.mode {
                Mode::Handoff => self.hand_over(run, &plan).await,
                Mode::Nested => self.run_nested(run, id, &plan).await,
                Mode::Start => self.start_conversation(run, &plan).await,
                Mode::New => Ok(AgentEnd::Result {
                    content: "a new conversation runs nothing here".into(),
                    is_error: true,
                }),
            }
        })
    }

    /// The conversation's agent becomes `plan.agent`, with its model and effort as a switch
    /// in the chip gives them; a change the person made during this turn is kept under it.
    /// The approval level stays the conversation's: the new agent's default sets none here.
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
        run.sync_title();
        run.conv.updated_at = self.ports.clock.now();
        run.turn.handed_from.push(from.clone());
        // The bound outlives the turn: the conversation's later turns stay within the tools
        // the agent it left had (recorded now, the run's own bounds with them).
        let bound = callers_bound(run);
        bind_to(&mut run.conv.tool_bound, [bound]);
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
