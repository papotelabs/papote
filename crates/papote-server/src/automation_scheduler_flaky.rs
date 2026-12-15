//! The scheduler tests' store: the store in memory, whose writes fail on purpose where the test
//! says, as a database that is busy or full would.

use async_trait::async_trait;
use papote_core::automation::memory::MemoryAutomations;
use papote_core::automation::{
    AutomationRef, AutomationRun, AutomationSchedule, AutomationStore, RunEnd,
};
use papote_core::ids::{ConversationId, RunId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::store::StoreError;
use papote_core::time::Timestamp;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

/// What may fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Op {
    /// `fail_open_automation_runs`, at the start.
    FailOpen,
    /// `end_automation_run`.
    End,
    /// `set_automation_schedule`.
    Schedule,
    /// `automation_runs`.
    Runs,
    /// `automation_approvals`.
    Approvals,
}

/// The store in memory (`inner`, which the test reads), failing the next calls of an [`Op`].
#[derive(Default)]
pub(super) struct Flaky {
    pub inner: Arc<MemoryAutomations>,
    fails: Mutex<HashMap<Op, usize>>,
}

impl Flaky {
    /// The next `n` calls of `op` fail.
    pub(super) fn fail(&self, op: Op, n: usize) {
        self.fails
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(op, n);
    }

    /// `Err` when this call of `op` is one to fail.
    fn this_call(&self, op: Op) -> Result<(), StoreError> {
        let mut fails = self.fails.lock().unwrap_or_else(|p| p.into_inner());
        match fails.get_mut(&op) {
            Some(n) if *n > 0 => {
                *n -= 1;
                Err(StoreError::Backend(format!("{op:?}: failing on purpose")))
            }
            _ => Ok(()),
        }
    }
}

#[async_trait]
impl AutomationStore for Flaky {
    async fn automation_approvals(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, String>, StoreError> {
        self.this_call(Op::Approvals)?;
        self.inner.automation_approvals(workspace, plugin).await
    }

    async fn approve_automation(
        &self,
        automation: &AutomationRef,
        shown: &str,
        current: &str,
    ) -> Result<bool, StoreError> {
        self.inner
            .approve_automation(automation, shown, current)
            .await
    }

    async fn revoke_automation(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        self.inner.revoke_automation(automation).await
    }

    async fn start_automation_run(
        &self,
        run: &AutomationRun,
        approved: &str,
    ) -> Result<bool, StoreError> {
        self.inner.start_automation_run(run, approved).await
    }

    async fn end_automation_run(&self, run: &RunId, end: RunEnd) -> Result<bool, StoreError> {
        self.this_call(Op::End)?;
        self.inner.end_automation_run(run, end).await
    }

    async fn automation_runs(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        self.this_call(Op::Runs)?;
        self.inner.automation_runs(automation).await
    }

    async fn purge_automation_runs(
        &self,
        automation: &AutomationRef,
        keep: usize,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        self.inner.purge_automation_runs(automation, keep).await
    }

    async fn fail_open_automation_runs(
        &self,
        at: Timestamp,
    ) -> Result<Vec<AutomationRun>, StoreError> {
        self.this_call(Op::FailOpen)?;
        self.inner.fail_open_automation_runs(at).await
    }

    async fn automation_schedules(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, AutomationSchedule>, StoreError> {
        self.inner.automation_schedules(workspace, plugin).await
    }

    async fn set_automation_schedule(
        &self,
        automation: &AutomationRef,
        schedule: AutomationSchedule,
    ) -> Result<(), StoreError> {
        self.this_call(Op::Schedule)?;
        self.inner
            .set_automation_schedule(automation, schedule)
            .await
    }

    async fn automation_cleanups(&self) -> Result<Vec<AutomationRun>, StoreError> {
        self.inner.automation_cleanups().await
    }

    async fn mark_automation_cleanup(&self, run: &AutomationRun) -> Result<(), StoreError> {
        self.inner.mark_automation_cleanup(run).await
    }

    async fn automation_cleaned(&self, conversations: &[ConversationId]) -> Result<(), StoreError> {
        self.inner.automation_cleaned(conversations).await
    }
}
