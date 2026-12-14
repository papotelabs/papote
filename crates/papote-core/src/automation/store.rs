//! Where the person's approvals of automations, their runs and their schedule are kept: the
//! person's SQLite store, never the workspace folder, which a clone brings.

use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;

/// Which automation: a key within one plugin of one workspace.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AutomationRef {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin that lists it.
    pub plugin: PluginId,
    /// Its key there ([`super::Automation::key`]).
    pub key: String,
}

/// One run of an automation: an unattended turn in a conversation of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationRun {
    /// The automation run.
    pub automation: AutomationRef,
    /// The run's id: the turn's.
    pub run: RunId,
    /// The conversation the turn ran in.
    pub conversation: ConversationId,
    /// When it started (UTC).
    pub started_at: Timestamp,
    /// How it ended; `None` while it runs.
    pub end: Option<RunEnd>,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEnd {
    /// When (UTC).
    pub at: Timestamp,
    /// Whether it gave an output.
    pub ok: bool,
    /// Why it failed, for the person; `None` when `ok`.
    pub error: Option<String>,
}

/// What the scheduler keeps of one automation between runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AutomationSchedule {
    /// When the trigger is next due (UTC); `None`: nothing is due.
    pub next_due: Option<Timestamp>,
    /// The due time of the last run skipped because the previous one was still going.
    pub last_skipped: Option<Timestamp>,
}

/// The store of automations' approvals, runs and schedule.
///
/// Invariants: an approval is written only by [`AutomationStore::approve_automation`], which
/// refuses a hash that is not the current one; a run id is recorded once; an automation has
/// at most one run going; a run ends once.
#[async_trait]
pub trait AutomationStore: Send + Sync {
    /// The hash approved for each key of `plugin` in `workspace`. An automation is approved
    /// while its [`super::Automation::hash`] equals it.
    async fn automation_approvals(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, String>, StoreError>;

    /// Approves `shown` for `automation`, only when it is `current`, the hash of the
    /// automation the core holds now: `false`, with nothing written, when the person approved
    /// from a panel showing an older one ("changed since shown").
    async fn approve_automation(
        &self,
        automation: &AutomationRef,
        shown: &str,
        current: &str,
    ) -> Result<bool, StoreError>;

    /// Turns `automation` off on this computer, or forgets one no longer listed: removes its
    /// approval, its runs and its schedule. Answers the runs removed, newest first, whose
    /// conversations the caller disposes of; each gets a cleanup marker in the same write
    /// ([`AutomationStore::automation_cleanups`]).
    async fn revoke_automation(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError>;

    /// Records that `run` started (its `end` is not read), in one write with its admission:
    /// `false`, with nothing written, when a run of that automation is still going (an
    /// automation has one run at most), or when the hash approved for it is not `approved`
    /// (turned off, changed, or never approved: a revoke that came first wins). [`StoreError`]
    /// when that run id is already recorded.
    async fn start_automation_run(
        &self,
        run: &AutomationRun,
        approved: &str,
    ) -> Result<bool, StoreError>;

    /// Records how `run` ended: `false`, with nothing written, when there is no such run or
    /// it already ended (the first end stands).
    async fn end_automation_run(&self, run: &RunId, end: RunEnd) -> Result<bool, StoreError>;

    /// The runs of `automation`, newest first.
    async fn automation_runs(
        &self,
        automation: &AutomationRef,
    ) -> Result<Vec<AutomationRun>, StoreError>;

    /// Keeps the newest `keep` runs of `automation` and removes the older ones that ended (a
    /// run still going is never removed). Answers the runs removed, newest first, each with
    /// its cleanup marker written in the same transaction.
    async fn purge_automation_runs(
        &self,
        automation: &AutomationRef,
        keep: usize,
    ) -> Result<Vec<AutomationRun>, StoreError>;

    /// At start: every run left open by a Papote that closed is ended at `at`, failed with
    /// [`super::CLOSED_DURING_RUN`]. Answers them as they are now, oldest first.
    async fn fail_open_automation_runs(
        &self,
        at: Timestamp,
    ) -> Result<Vec<AutomationRun>, StoreError>;

    /// The schedule of each key of `plugin` in `workspace` that has one.
    async fn automation_schedules(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<BTreeMap<String, AutomationSchedule>, StoreError>;

    /// Replaces the schedule of `automation`.
    async fn set_automation_schedule(
        &self,
        automation: &AutomationRef,
        schedule: AutomationSchedule,
    ) -> Result<(), StoreError>;

    /// The runs removed whose conversations are not yet known gone, oldest first. Every write
    /// that removes run rows (a revoke, a purge, a plugin leaving a workspace's added list, a
    /// workspace deleted) marks their conversations in the same transaction, so a cleanup
    /// cut off by a failure or a closed Papote is found and tried again.
    async fn automation_cleanups(&self) -> Result<Vec<AutomationRun>, StoreError>;

    /// Marks for cleanup the conversation of `run`, which no run row holds: a run opened but
    /// never recorded as started, whose conversation could not be removed at once. Found by
    /// [`AutomationStore::automation_cleanups`] like the others; marking it twice is once.
    async fn mark_automation_cleanup(&self, run: &AutomationRun) -> Result<(), StoreError>;

    /// Drops the cleanup markers of `conversations`, now gone. Unknown ones are ignored.
    async fn automation_cleaned(&self, conversations: &[ConversationId]) -> Result<(), StoreError>;
}
