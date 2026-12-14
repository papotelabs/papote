//! [`AutomationStore`] in memory, for tests: the same invariants as the SQLite store's.

use super::{
    AutomationRef, AutomationRun, AutomationSchedule, AutomationStore, CLOSED_DURING_RUN, RunEnd,
};
use crate::ids::{RunId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

#[derive(Default)]
struct Rows {
    approvals: BTreeMap<AutomationRef, String>,
    /// In the order they were recorded.
    runs: Vec<AutomationRun>,
    schedules: BTreeMap<AutomationRef, AutomationSchedule>,
}

impl Rows {
    /// The runs of `at`, newest first.
    fn runs_of(&self, at: &AutomationRef) -> Vec<AutomationRun> {
        let mut runs: Vec<AutomationRun> = self
            .runs
            .iter()
            .filter(|run| &run.automation == at)
            .cloned()
            .collect();
        runs.sort_by(|a, b| (b.started_at, b.run.as_str()).cmp(&(a.started_at, a.run.as_str())));
        runs
    }
}

/// The approvals, runs and schedules of automations, kept in memory.
#[derive(Default)]
pub struct MemoryAutomations(Mutex<Rows>);

impl MemoryAutomations {
    fn rows(&self) -> MutexGuard<'_, Rows> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// What `rows` keeps for each key of `plugin` in `ws`.
fn per_key<T: Clone>(
    rows: &BTreeMap<AutomationRef, T>,
    ws: &WorkspaceSlug,
    plugin: &PluginId,
) -> BTreeMap<String, T> {
    rows.iter()
        .filter(|(at, _)| &at.workspace == ws && &at.plugin == plugin)
        .map(|(at, value)| (at.key.clone(), value.clone()))
        .collect()
}

#[async_trait]
impl AutomationStore for MemoryAutomations {
    async fn automation_approvals(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, String>, StoreError> {
        Ok(per_key(&self.rows().approvals, workspace, plugin))
    }

    async fn approve_automation(
        &self,
        automation: &AutomationRef,
        shown: &str,
        current: &str,
    ) -> Result<bool, StoreError> {
        if shown != current {
            return Ok(false);
        }
        self.rows()
            .approvals
            .insert(automation.clone(), current.to_owned());
        Ok(true)
    }

    async fn revoke_automation(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        let mut rows = self.rows();
        let removed = rows.runs_of(automation);
        rows.approvals.remove(automation);
        rows.schedules.remove(automation);
        rows.runs.retain(|run| &run.automation != automation);
        Ok(removed)
    }

    async fn start_automation_run(&self, run: &AutomationRun) -> Result<bool, StoreError> {
        let mut rows = self.rows();
        if rows.runs.iter().any(|r| r.run == run.run) {
            return Err(StoreError::Backend(format!(
                "run {} is already recorded",
                run.run
            )));
        }
        let going = |r: &AutomationRun| r.automation == run.automation && r.end.is_none();
        if rows.runs.iter().any(going) {
            return Ok(false);
        }
        rows.runs.push(AutomationRun {
            end: None,
            ..run.clone()
        });
        Ok(true)
    }

    async fn end_automation_run(&self, run: &RunId, end: RunEnd) -> Result<bool, StoreError> {
        let mut rows = self.rows();
        match rows
            .runs
            .iter_mut()
            .find(|r| &r.run == run && r.end.is_none())
        {
            Some(open) => {
                open.end = Some(end);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    async fn automation_runs(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        Ok(self.rows().runs_of(automation))
    }

    async fn purge_automation_runs(
        &self,
        automation: &AutomationRef,
        keep: usize,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        let mut rows = self.rows();
        let removed: Vec<AutomationRun> = rows
            .runs_of(automation)
            .into_iter()
            .skip(keep)
            .filter(|run| run.end.is_some())
            .collect();
        rows.runs
            .retain(|run| !removed.iter().any(|gone| gone.run == run.run));
        Ok(removed)
    }

    async fn fail_open_automation_runs(
        &self,
        at: Timestamp,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        let mut rows = self.rows();
        let mut failed = Vec::new();
        for run in rows.runs.iter_mut().filter(|run| run.end.is_none()) {
            run.end = Some(RunEnd {
                at: at.max(run.started_at),
                ok: false,
                error: Some(CLOSED_DURING_RUN.to_owned()),
            });
            failed.push(run.clone());
        }
        failed.sort_by(|a, b| (a.started_at, a.run.as_str()).cmp(&(b.started_at, b.run.as_str())));
        Ok(failed)
    }

    async fn automation_schedules(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, AutomationSchedule>, StoreError> {
        Ok(per_key(&self.rows().schedules, workspace, plugin))
    }

    async fn set_automation_schedule(
        &self,
        automation: &AutomationRef,
        schedule: AutomationSchedule,
    ) -> Result<(), StoreError> {
        self.rows().schedules.insert(automation.clone(), schedule);
        Ok(())
    }
}
