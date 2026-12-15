//! The states of a plugin's automations as [`Automations`] reads them: what `automation.state`
//! answers and `automation.changed` sends, from the list synced, the store and the facts that
//! hold a run back.

use super::{Automations, reference};
use crate::automation::{
    Automation, AutomationBlocked, AutomationBlockedReason, AutomationError, AutomationRef,
    AutomationState, RunFacts,
};
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;

impl Automations {
    /// `automation.state`: the state of each automation `plugin` lists in `ws`, in the
    /// list's order; with `keys`, only those (a key not listed has no state).
    pub async fn states(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        keys: Option<&[String]>,
    ) -> Result<Vec<AutomationState>, AutomationError> {
        self.states_under(ws, plugin, keys, None).await
    }

    /// [`Automations::states`] under `given` facts when there are, else as the scheduler
    /// finds them now.
    pub(super) async fn states_under(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        keys: Option<&[String]>,
        given: Option<RunFacts>,
    ) -> Result<Vec<AutomationState>, AutomationError> {
        let listed: Vec<Automation> = self
            .listed_by(ws, plugin)
            .into_iter()
            .filter(|a| keys.is_none_or(|keys| keys.contains(&a.key)))
            .collect();
        if listed.is_empty() {
            return Ok(Vec::new());
        }
        let approvals = self.store.automation_approvals(ws, plugin).await?;
        let schedules = self.store.automation_schedules(ws, plugin).await?;
        // Where they would run, as the scheduler finds it now; without a scheduler, only the
        // agents: one removed since the sync holds its automations back.
        let facts = match given {
            Some(given) => Some(given),
            None => self.starter().run_facts(ws, plugin).await,
        };
        let names = match facts {
            Some(_) => None,
            None => self.agents.agent_names(ws).await,
        };
        let mut states = Vec::with_capacity(listed.len());
        for automation in &listed {
            let at = reference(ws, plugin, &automation.key);
            let runs = self.store.automation_runs(&at).await?;
            let gone = names
                .as_ref()
                .is_some_and(|n| !n.contains(&automation.agent));
            let blocked = match &facts {
                Some(facts) => facts.blocked(automation),
                None => gone.then(|| AutomationBlocked {
                    reason: AutomationBlockedReason::UnknownAgent,
                    name: Some(automation.agent.clone()),
                }),
            };
            states.push(AutomationState::of(
                automation,
                approvals.get(&automation.key).map(String::as_str),
                &runs,
                schedules.get(&automation.key),
                blocked,
            ));
        }
        Ok(states)
    }

    /// The state of the one automation `at`, which must be listed.
    pub(super) async fn state(
        &self,
        at: &AutomationRef,
    ) -> Result<AutomationState, AutomationError> {
        let keys = [at.key.clone()];
        let states = self.states(&at.workspace, &at.plugin, Some(&keys)).await?;
        states
            .into_iter()
            .next()
            .ok_or_else(|| AutomationError::Unknown(at.key.clone()))
    }
}
