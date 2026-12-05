//! The `ActivityStore` port: where the plugins' Activity log is kept between starts (wiki:
//! MVP scope, row 169). SQLite in `papote-store-sqlite`, in memory in the fakes.
//!
//! The [`super::activity_log::ActivityLog`] numbers entries and keeps the newest in memory for
//! the topic; this port keeps them all (and totals them for `activity.usage`), within the
//! workspace's retention
//! ([`crate::conversation::WorkspaceSettings::activity_keep_days`] and
//! [`crate::conversation::WorkspaceSettings::activity_max_entries`]), and answers
//! `activity.list`.
//!
//! Invariants an implementation keeps:
//! - The last number of a workspace never goes down, and survives its entries being removed,
//!   so numbering resumes after it at the next start and a number is never given twice.
//! - Removal only ever takes the oldest entries (by age, then by count), so what is kept of a
//!   workspace is always a run of consecutive numbers ending at its newest.

use super::activity_log::{ActivityEntry, ActivityFilter};
use super::usage::PluginUsage;
use crate::conversation::WorkspaceSettings;
use crate::ids::WorkspaceSlug;
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::BTreeMap;

/// One day in milliseconds, for the age limit.
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

/// How much of a workspace's log is kept, from its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityRetention {
    /// Entries dated before `now - keep_days` go.
    pub keep_days: u32,
    /// At most this many newest entries stay.
    pub max_entries: u32,
}

impl ActivityRetention {
    /// The retention a workspace's settings name.
    pub fn of(settings: &WorkspaceSettings) -> Self {
        Self {
            keep_days: settings.activity_keep_days,
            max_entries: settings.activity_max_entries,
        }
    }

    /// The date before which entries go, `now` being `now`.
    pub fn cutoff(&self, now: Timestamp) -> Timestamp {
        Timestamp(
            now.0
                .saturating_sub(i64::from(self.keep_days).saturating_mul(DAY_MS)),
        )
    }
}

impl Default for ActivityRetention {
    fn default() -> Self {
        Self::of(&WorkspaceSettings::default())
    }
}

/// Persistent storage of the Activity log.
#[async_trait]
pub trait ActivityStore: Send + Sync {
    /// The last number given in each workspace that ever had an entry, kept when the entries
    /// themselves have been removed.
    async fn activity_last_numbers(&self) -> Result<BTreeMap<WorkspaceSlug, u64>, StoreError>;

    /// Writes `entries` (of any workspaces) in one transaction, and raises each workspace's
    /// last number to the highest written. An entry whose workspace and number are already
    /// kept replaces it.
    async fn append_activity(&self, entries: &[ActivityEntry]) -> Result<(), StoreError>;

    /// The entries of `workspace` that `filter` keeps, newest first, at most
    /// `filter.limit` (and never more than [`super::activity_log::MAX_LIST`]).
    async fn list_activity(
        &self,
        workspace: &WorkspaceSlug,
        filter: &ActivityFilter,
    ) -> Result<Vec<ActivityEntry>, StoreError>;

    /// The usage totals of `workspace` per plugin ([`super::usage`]), over the entries dated
    /// at or after `since` (all retained when `None`), of `plugin` only when given; sorted by
    /// plugin id, a plugin with no entry left out. Computed by the store, not by reading the
    /// entries out.
    async fn activity_usage(
        &self,
        workspace: &WorkspaceSlug,
        plugin: Option<&str>,
        since: Option<Timestamp>,
    ) -> Result<Vec<PluginUsage>, StoreError>;

    /// Removes the entries of `workspace` dated before `before`, then all but the newest
    /// `keep`. Returns how many went. Cheap when nothing goes (both are index lookups).
    async fn prune_activity(
        &self,
        workspace: &WorkspaceSlug,
        before: Timestamp,
        keep: u64,
    ) -> Result<u64, StoreError>;
}
