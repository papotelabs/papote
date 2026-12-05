//! An [`ActivityStore`] in memory, for tests here and in other crates (feature `fakes`). It
//! keeps the port's invariants the way the SQLite store does, so the log's tests hold for both.

use super::activity_log::{ActivityEntry, ActivityFilter};
use super::activity_store::ActivityStore;
use super::usage::{PluginUsage, tally};
use crate::ids::WorkspaceSlug;
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Default)]
struct Tables {
    entries: BTreeMap<(WorkspaceSlug, u64), ActivityEntry>,
    last: BTreeMap<WorkspaceSlug, u64>,
}

/// The activity store in memory. `appends` counts the batches written; `fail` makes the next
/// writes fail, as a locked database would.
#[derive(Debug, Default)]
pub struct MemoryActivityStore {
    tables: Mutex<Tables>,
    appends: AtomicU64,
    fail: AtomicBool,
}

impl MemoryActivityStore {
    fn lock(&self) -> MutexGuard<'_, Tables> {
        // A test that panicked while holding the lock already failed; keep going with the data.
        self.tables.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Batches written so far.
    pub fn appends(&self) -> u64 {
        self.appends.load(Ordering::SeqCst)
    }

    /// Makes writes fail (`true`) or succeed again.
    pub fn fail_writes(&self, fail: bool) {
        self.fail.store(fail, Ordering::SeqCst);
    }

    /// The numbers kept for `workspace`, oldest first.
    pub fn numbers(&self, workspace: &WorkspaceSlug) -> Vec<u64> {
        self.lock()
            .entries
            .keys()
            .filter(|(w, _)| w == workspace)
            .map(|(_, n)| *n)
            .collect()
    }
}

#[async_trait]
impl ActivityStore for MemoryActivityStore {
    async fn activity_last_numbers(&self) -> Result<BTreeMap<WorkspaceSlug, u64>, StoreError> {
        Ok(self.lock().last.clone())
    }

    async fn append_activity(&self, entries: &[ActivityEntry]) -> Result<(), StoreError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(StoreError::Backend("the database is locked".into()));
        }
        let mut t = self.lock();
        for e in entries {
            let ws = e.activity.workspace.clone();
            let last = t.last.entry(ws.clone()).or_default();
            *last = (*last).max(e.number);
            t.entries.insert((ws, e.number), e.clone());
        }
        self.appends.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn activity_usage(
        &self,
        workspace: &WorkspaceSlug,
        plugin: Option<&str>,
        since: Option<Timestamp>,
    ) -> Result<Vec<PluginUsage>, StoreError> {
        let t = self.lock();
        Ok(tally(t.entries.values().filter(|e| {
            e.activity.workspace == *workspace
                && plugin.is_none_or(|p| e.activity.plugin.as_str() == p)
                && since.is_none_or(|s| e.at >= s)
        })))
    }

    async fn list_activity(
        &self,
        workspace: &WorkspaceSlug,
        filter: &ActivityFilter,
    ) -> Result<Vec<ActivityEntry>, StoreError> {
        let t = self.lock();
        Ok(t.entries
            .iter()
            .rev()
            .filter(|((w, n), e)| {
                w == workspace
                    && filter.before.is_none_or(|b| *n < b)
                    && filter
                        .plugin
                        .as_deref()
                        .is_none_or(|p| e.activity.plugin.as_str() == p)
                    && filter.outcome.is_none_or(|o| e.activity.outcome == o)
            })
            .take(filter.capped_limit())
            .map(|(_, e)| e.clone())
            .collect())
    }

    async fn prune_activity(
        &self,
        workspace: &WorkspaceSlug,
        before: Timestamp,
        keep: u64,
    ) -> Result<u64, StoreError> {
        let mut t = self.lock();
        let last = t.last.get(workspace).copied().unwrap_or(0);
        let floor = last.saturating_sub(keep);
        let before_len = t.entries.len();
        t.entries
            .retain(|(w, n), e| w != workspace || (*n > floor && e.at >= before));
        Ok((before_len - t.entries.len()) as u64)
    }
}
