//! `papote.get_agent_defaults` and `papote.set_agent_defaults`
//! ([`crate::agent_defaults_tool`]): the read, and the change held on the gate's card or
//! applied at once as the conversation's approval level says. An applied change goes through
//! [`Engine::set_agent_default`], as Settings › Agents does, so the workspace's views see it
//! (`set ["agentDefaults", <agent>]` on the workspace's topic).

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::tools::ToolStep;
use crate::agent_default::AgentDefaultView;
use crate::agent_defaults_plan::{self as planning, Plan};
use crate::agent_defaults_tool::{self as tool, SET_AGENT_DEFAULTS};
use crate::card::{Card, CardBody};
use crate::choice::{AgentOption, ChoiceOptions};
use crate::confirm;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::State;
use serde_json::Value;

/// The refusal of a level that denies [`tool::CHANGE_ACT`].
const DENIED: &str =
    "refused by the agent's approval level: it may not change the agents' defaults here";

impl Engine {
    /// `papote.get_agent_defaults`: read again at each call, so an agent file edited or a
    /// default changed during the conversation shows.
    pub(super) async fn get_agent_defaults_tool(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        if let Err(e) = tool::parse_get(input) {
            return failed(e);
        }
        let (rows, options) = match self.defaults_and_options(ws).await {
            Ok(read) => read,
            Err(e) => return failed(e),
        };
        match self.ports.store.general_agent_default(ws).await {
            Ok(general) => done(tool::listed(&rows, general.as_ref(), &options)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// `papote.set_agent_defaults`: refused with the valid names when it names something
    /// unknown, then judged by the level as [`tool::CHANGE_ACT`]: held on the gate's card
    /// (a confirmed card runs [`Engine::apply_agent_defaults_call`]), applied at once, or
    /// refused.
    pub(super) async fn set_agent_defaults_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        // From the read to the write: the plan is a whole default built over the one read, so
        // a change saved in between would be written over.
        let _edit = self.edit_workspace(ws).await;
        let plan = match self.plan_agent_defaults(ws, input).await {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        if plan.unchanged() {
            return done(planning::unchanged_text(&plan));
        }
        match self.judge(run, tool::CHANGE_ACT).state {
            State::Deny => failed(DENIED),
            State::Allow => self.apply_agent_defaults(ws, &plan, false).await,
            State::Ask => {
                let data = planning::confirmation(&plan);
                let text = confirm::fallback(&data);
                let card = self.new_card(
                    &run.turn,
                    Some(id.clone()),
                    CardBody::Confirmation(data),
                    text,
                );
                ToolStep::Show(Box::new(card))
            }
        }
    }

    /// Runs a `papote.set_agent_defaults` call the person confirmed on the gate's `card`,
    /// planned again: the agents and the providers may have changed while the card waited. The
    /// change is judged again by the resumed run's level (a Deny refuses), and a plan with a
    /// line the card did not show (another provider resolved for a model named alone) waits on
    /// a new card ([`Engine::reconfirm`]).
    pub(super) async fn apply_agent_defaults_call(
        &self,
        run: &Run,
        card: &Card,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return failed(format!("unknown tool: {SET_AGENT_DEFAULTS}"));
        };
        // From the read to the write, as at the call.
        let _edit = self.edit_workspace(ws).await;
        let plan = match self.plan_agent_defaults(ws, input).await {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        if plan.unchanged() {
            return done(planning::unchanged_text(&plan));
        }
        if matches!(self.judge(run, tool::CHANGE_ACT).state, State::Deny) {
            return failed(DENIED);
        }
        if let Some(again) = self.reconfirm(run, id, card, planning::confirmation(&plan)) {
            return again;
        }
        self.apply_agent_defaults(ws, &plan, true).await
    }

    /// The call `input` checked against the workspace as it is now; the error is the call's.
    async fn plan_agent_defaults(&self, ws: &WorkspaceSlug, input: &Value) -> Result<Plan, String> {
        let change = tool::parse_set(input)?;
        let (rows, options) = self.defaults_and_options(ws).await?;
        planning::plan(&rows, &options, &change)
    }

    /// Writes `plan`; the caller holds the workspace since it planned.
    async fn apply_agent_defaults(&self, ws: &WorkspaceSlug, plan: &Plan, asked: bool) -> ToolStep {
        let after = Some(plan.after.clone());
        match self.write_agent_default(ws, &plan.agent, after).await {
            Ok(row) => done(planning::changed_text(plan, &row.resolved, asked)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// The rows of Settings › Agents and what can be chosen for them, the agents read once:
    /// the options' agents are the rows'.
    async fn defaults_and_options(
        &self,
        ws: &WorkspaceSlug,
    ) -> Result<(Vec<AgentDefaultView>, ChoiceOptions), String> {
        let rows = self.agent_defaults(ws).await.map_err(|e| e.to_string())?;
        let mut options = self.choice_options();
        options.agents = rows
            .iter()
            .map(|r| AgentOption {
                name: r.name.clone(),
                label: r.label.clone(),
            })
            .collect();
        Ok((rows, options))
    }
}
