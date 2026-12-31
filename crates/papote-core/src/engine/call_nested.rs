//! `papote.call_agent` in mode `nested` ([`super::call_agent`]): the run saved in a turn of its
//! own and driven beside its caller's call. A caller that draws on a budget pool, or leads
//! one ([`super::start`]), runs it on what is left of the pool, and its steps count there.

use super::call_agent::AgentEnd;
use super::drive::Run;
use super::last_reply::last_reply_text;
use super::{Engine, EngineError};
use crate::call_agent::{self, CallPlan};
use crate::choice::ChoicePatch;
use crate::conversation::{ConversationState, Turn, TurnParent, TurnStatus, usd_to_micros};
use crate::ids::{MessageId, RunId, ToolCallId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::store::ChangeSet;

impl Engine {
    /// `nested`: starts the run, or takes it up where a card left it, and has it driven until
    /// it ends or waits: by the turn's driver, beside this call, never inside it
    /// ([`super::beside`]), so a call tree's depth adds nothing to the stack.
    pub(super) async fn run_nested(
        &self,
        run: &mut Run,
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
            None => match self.start_nested(run, id, plan).await? {
                Some(turn) => turn,
                None => return Ok(super::start::refused(super::start::POOL_SPENT)),
            },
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
        agent.caller = Some(run.tool_filter());
        let history = self.history_of(&run.conv.id, &turn).await?;
        let (spent, steps_before) = (turn.cost_micros, turn.steps);
        let (plan_before, session_before) = (
            turn.plan_micros,
            turn.parent
                .as_ref()
                .and_then(|p| p.outside_session.as_deref())
                .map_or((0, 0), |s| (s.plan_micros, s.plan_cost_micros)),
        );
        let provider = self.ports.providers.get(&choice.provider);
        let level = self.level_for(slug.as_ref(), &choice.approval_mode).await;
        let nested = run.nested(turn, history, choice, level, provider, agent);
        let nested = super::beside::drive_beside(nested).await?;
        // Back in the caller: the conversation's counts as the run left them, its cost and
        // steps in the caller's turn too, so the caller's cap (and its pool) counts them.
        let cost = nested.turn.cost_micros.saturating_sub(spent);
        run.turn.cost_micros = run.turn.cost_micros.saturating_add(cost);
        // Steps only where a pool is shared: a caller's own cap has never counted them.
        if run.turn.pool.is_some() || self.started_any(&run.conv).await? {
            let steps = nested.turn.steps.saturating_sub(steps_before);
            run.turn.steps = run.turn.steps.saturating_add(steps);
        }
        run.conv = nested.conv.clone();
        // What the nested run used of a plan goes to the caller's turn the same way; its
        // session is the run's own, so the conversation's totals take its change here.
        // A caller that is not on a plan keeps its dollar count: its cap has one unit.
        if let (Some(used), Some(own)) = (nested.turn.plan_micros, run.turn.plan_micros) {
            let used = used.saturating_sub(plan_before.unwrap_or(0));
            run.turn.plan_micros = Some(own.saturating_add(used));
        }
        if let Some(session) = nested
            .turn
            .parent
            .as_ref()
            .and_then(|p| p.outside_session.as_deref())
            && let Some(own) = run.conv.outside_session.as_deref_mut()
        {
            own.plan_micros = own
                .plan_micros
                .saturating_add(session.plan_micros.saturating_sub(session_before.0));
            own.plan_cost_micros = own
                .plan_cost_micros
                .saturating_add(session.plan_cost_micros.saturating_sub(session_before.1));
        }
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
    pub(super) async fn nested_of(
        &self,
        run: &Run,
        id: &ToolCallId,
    ) -> Result<Option<Turn>, EngineError> {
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

    /// Saves a nested run, `running`, with its first message: the task. `None` when the pool
    /// the caller draws on has nothing left to run it on.
    async fn start_nested(
        &self,
        run: &mut Run,
        id: &ToolCallId,
        plan: &CallPlan,
    ) -> Result<Option<Turn>, EngineError> {
        let settings = self.settings_of(&run.conv).await?;
        let Some((step_allowance, cost_allowance_micros)) = self
            .nested_allowance(
                run,
                settings.max_steps_per_turn,
                usd_to_micros(settings.max_cost_per_turn),
            )
            .await?
        else {
            return Ok(None);
        };
        let now = self.ports.clock.now();
        let turn = Turn {
            id: RunId::generate(self.ports.ids.as_ref()),
            conversation_id: run.conv.id.clone(),
            status: TurnStatus::Running,
            steps: 0,
            step_allowance,
            cost_micros: 0,
            cost_allowance_micros,
            plan_micros: None,
            plan_mark: None,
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
            unattended: run.turn.unattended,
            pool: None,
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
            prompt_sources: None,
            agent: None,
        };
        let label = self
            .agent_label(run.conv.workspace.as_ref(), &plan.agent)
            .await?;
        let card = self.agent_call_card(&run.turn, id, plan, &label, &turn);
        run.conv.message_count = run.conv.message_count.saturating_add(1);
        run.conv.updated_at = now;
        run.sync_title();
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
        Ok(Some(turn))
    }

    /// The called agent's PAME: the caller's, switched to it as the chip would switch. Its
    /// approval level is the caller's as it stands now ([`Run::approval_mode`]), never the one
    /// its default names; it follows a change made during the turn, as every gate does.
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
        let mut caller = run.choice.clone();
        caller.approval_mode = run.approval_mode();
        Ok(options.apply(&caller, &full)?)
    }
}

/// The result of a nested run that completed: its last reply's text.
fn completed(agent: &str, history: &[Message]) -> AgentEnd {
    let last = last_reply_text(history);
    AgentEnd::Result {
        content: call_agent::completed_text(agent, last.as_deref()),
        is_error: false,
    }
}
