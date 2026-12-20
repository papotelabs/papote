//! `papote.get_agent_defaults` and `papote.set_agent_defaults`
//! ([`crate::agent_defaults_tool`]): the read, and the change held on the gate's card or
//! applied at once as the conversation's approval level says. An applied change goes through
//! [`Engine::set_agent_default`] (the general default through
//! [`Engine::set_general_agent_default`]), as Settings › Agents does, so the workspace's views
//! see it (`set ["agentDefaults", <agent>]` or `set ["generalAgentDefault"]` on the
//! workspace's topic).

use super::Engine;
use super::conversation_level_tool::LEVEL_DENIED;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::settings_reconfirm::details_lines;
use super::tools::ToolStep;
use crate::agent_default::AgentDefaultView;
use crate::agent_defaults_plan::{self as planning, Plan};
use crate::agent_defaults_tool::{self as tool, SET_AGENT_DEFAULTS};
use crate::approval_levels::LevelScope;
use crate::card::Card;
use crate::choice::{AgentOption, ApprovalMode, ChoiceOptions};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::level_change::{LEVEL_ACT, LevelMove};
use crate::permission_items::State;
use serde_json::Value;

/// The refusal of a level that denies [`tool::CHANGE_ACT`].
const DENIED: &str =
    "refused by the agent's approval level: it may not change the agents' defaults here";

/// A checked call: its plan, and for a change of approval level, the move of the level new
/// conversations get.
struct Planned {
    plan: Plan,
    moved: Option<LevelMove>,
}

/// What the turn's level answers a plan: refused (with why), applied at once, or asked.
enum Judged {
    Refused(&'static str),
    Allowed,
    Asked,
}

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
        let levels: Vec<(String, String)> =
            match self.levels(&LevelScope::Workspace(ws.clone())).await {
                Ok(levels) => levels
                    .into_iter()
                    .map(|l| (l.level.id, l.level.name))
                    .collect(),
                Err(e) => return failed(e.to_string()),
            };
        match self.ports.store.general_agent_default(ws).await {
            Ok(general) => done(tool::listed(&rows, general.as_ref(), &options, &levels)),
            Err(e) => failed(e.to_string()),
        }
    }

    /// `papote.set_agent_defaults`: refused with the valid names when it names something
    /// unknown, then judged by the level as [`tool::CHANGE_ACT`] for the provider, model and
    /// effort and [`LEVEL_ACT`] for the approval level: held on one gate card (a confirmed
    /// card runs [`Engine::apply_agent_defaults_call`]), applied at once, or refused.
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
        let planned = match self.plan_agent_defaults(ws, input).await {
            Ok(planned) => planned,
            Err(e) => return failed(e),
        };
        if planned.plan.unchanged() {
            return done(planning::unchanged_text(&planned.plan));
        }
        match self.judge_defaults(run, &planned) {
            Judged::Refused(why) => failed(why),
            Judged::Allowed => self.apply_agent_defaults(ws, &planned, false).await,
            Judged::Asked => {
                let data = planning::confirmation(&planned.plan, planned.moved.as_ref());
                let lines = details_lines(&data.details);
                self.show_settings_card(run, id, data, lines)
            }
        }
    }

    /// Runs a `papote.set_agent_defaults` call the person confirmed on the gate's `card`,
    /// planned again: the agents, the providers and the levels may have changed while the card
    /// waited. The change is judged again by the resumed run's level (a Deny refuses), and a
    /// plan with a line the card did not show (another provider resolved for a model named
    /// alone) waits on a new card ([`Engine::reconfirm`]).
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
        let planned = match self.plan_agent_defaults(ws, input).await {
            Ok(planned) => planned,
            Err(e) => return failed(e),
        };
        if planned.plan.unchanged() {
            return done(planning::unchanged_text(&planned.plan));
        }
        if let Judged::Refused(why) = self.judge_defaults(run, &planned) {
            return failed(why);
        }
        let fresh = planning::confirmation(&planned.plan, planned.moved.as_ref());
        let lines = details_lines(&fresh.details);
        if let Some(again) = self.reconfirm(run, id, card, fresh, lines) {
            return again;
        }
        self.apply_agent_defaults(ws, &planned, true).await
    }

    /// What `run`'s level answers `planned`, one act per part it changes: a Deny of either
    /// refuses, an Ask of either asks, and a level that lets more through asks unless `run`'s
    /// level never asks.
    fn judge_defaults(&self, run: &Run, planned: &Planned) -> Judged {
        let mut states = Vec::new();
        if planned.plan.changes_values() {
            states.push((self.judge(run, tool::CHANGE_ACT).state, DENIED));
        }
        if planned.plan.level.is_some() {
            states.push((self.judge(run, LEVEL_ACT).state, LEVEL_DENIED));
        }
        if let Some((_, why)) = states.iter().find(|(s, _)| *s == State::Deny) {
            return Judged::Refused(why);
        }
        let widens = planned.moved.as_ref().is_some_and(|m| m.widens) && !self.never_asks(run);
        if widens || states.iter().any(|(s, _)| *s == State::Ask) {
            Judged::Asked
        } else {
            Judged::Allowed
        }
    }

    /// The call `input` checked against the workspace as it is now; the error is the call's.
    /// A level change is read as the move of the level new conversations get: the default's
    /// own, else the one it inherits (the general default's, else Papote's default).
    async fn plan_agent_defaults(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<Planned, String> {
        let change = tool::parse_set(input)?;
        if let Some(Some(level)) = &change.approval_level {
            self.known_level(Some(ws), level).await?;
        }
        let general = self.ports.store.general_agent_default(ws).await;
        let general = general.map_err(|e| e.to_string())?;
        let plan = if change.is_general() {
            self.workspace(ws).await.map_err(|e| e.to_string())?;
            planning::plan_general(general.as_ref(), &change)
        } else {
            let (rows, options) = self.defaults_and_options(ws).await?;
            planning::plan(&rows, &options, &change)?
        };
        let moved = match &plan.level {
            Some(level) => {
                let inherited = match &general {
                    Some(g) if !plan.is_general() => g.approval_mode.clone().unwrap_or_default(),
                    _ => ApprovalMode::default(),
                };
                let from = level.before.clone().unwrap_or_else(|| inherited.clone());
                let to = level.after.clone().unwrap_or(inherited);
                Some(self.level_move(Some(ws), &from, &to).await)
            }
            None => None,
        };
        Ok(Planned { plan, moved })
    }

    /// Writes the plan; the caller holds the workspace since it planned.
    async fn apply_agent_defaults(
        &self,
        ws: &WorkspaceSlug,
        planned: &Planned,
        asked: bool,
    ) -> ToolStep {
        let Planned { plan, moved } = planned;
        let after = Some(plan.after.clone());
        if plan.is_general() {
            return match self.write_general_agent_default(ws, after).await {
                Ok(_) => done(planning::changed_text(plan, None, moved.as_ref(), asked)),
                Err(e) => failed(e.to_string()),
            };
        }
        match self.write_agent_default(ws, &plan.agent, after).await {
            Ok(row) => done(planning::changed_text(
                plan,
                Some(&row.resolved),
                moved.as_ref(),
                asked,
            )),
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
