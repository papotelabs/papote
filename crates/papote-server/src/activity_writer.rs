//! Writes the Activity log to its store in batches (wiki: Plugin sandbox › Activity in the core).
//!
//! [`papote_core::plugin::activity_log::ActivityLog::record`] only queues: the runner's reports
//! never wait on the disk. Every [`FLUSH_EVERY`] this writer takes what is queued and writes it
//! in one transaction, then prunes the workspaces it touched by their retention; every
//! [`PRUNE_EVERY`] it prunes every workspace, so age applies to a quiet one too. `activity.list`
//! flushes first, so it answers what was recorded before it. One flush runs at a time.

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity_log::{ActivityEntry, ActivityFilter, ActivityLog};
use papote_core::plugin::activity_store::ActivityStore;
use papote_core::plugin::usage::{PluginUsage, UsageWindow};
use papote_core::store::{Store, StoreError};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

/// How often what is queued is written. Short enough that a restart loses little, long
/// enough that a burst of reports is one transaction.
pub const FLUSH_EVERY: Duration = Duration::from_millis(500);

/// How often every workspace is pruned by its retention.
pub const PRUNE_EVERY: Duration = Duration::from_secs(60 * 60);

/// The log, its store, and the store the workspaces' retention is read from.
pub struct ActivityWriter {
    log: Arc<ActivityLog>,
    activity: Arc<dyn ActivityStore>,
    store: Arc<dyn Store>,
    /// Held by each flush and prune, so they never overlap.
    busy: Mutex<()>,
}

impl ActivityWriter {
    /// A writer of `log` to `activity`; nothing runs until [`ActivityWriter::start`].
    pub fn new(
        log: Arc<ActivityLog>,
        activity: Arc<dyn ActivityStore>,
        store: Arc<dyn Store>,
    ) -> Self {
        Self {
            log,
            activity,
            store,
            busy: Mutex::new(()),
        }
    }

    /// Prunes every workspace, seeds the log's windows and numbering from the store, then
    /// starts the timer that flushes and prunes. Call once at start, before any plugin runs.
    pub async fn start(self: &Arc<Self>) -> Result<JoinHandle<()>, StoreError> {
        self.prune_all().await?;
        self.log.load(self.activity.as_ref()).await?;
        let writer = self.clone();
        Ok(tokio::spawn(async move {
            let mut flush = tokio::time::interval(FLUSH_EVERY);
            let mut prune = tokio::time::interval(PRUNE_EVERY);
            flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            prune.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // The first tick of an interval is at once; start just pruned.
            prune.tick().await;
            loop {
                tokio::select! {
                    _ = flush.tick() => writer.flush_logged().await,
                    _ = prune.tick() => {
                        if let Err(e) = writer.prune_all().await {
                            eprintln!("papote-server: activity: pruning failed: {e}");
                        }
                    }
                }
            }
        }))
    }

    /// Writes what is queued now. A failed write stays queued for the next flush.
    pub async fn flush(&self) -> Result<(), StoreError> {
        let _busy = self.busy.lock().await;
        let report = self
            .log
            .flush(self.activity.as_ref(), self.store.as_ref())
            .await?;
        if report.dropped > 0 {
            eprintln!(
                "papote-server: activity: {} entries dropped unwritten (the queue was full)",
                report.dropped
            );
        }
        Ok(())
    }

    /// [`ActivityWriter::flush`], its failure logged: for the timer and the shutdown.
    pub async fn flush_logged(&self) {
        if let Err(e) = self.flush().await {
            eprintln!("papote-server: activity: writing failed, kept for the next try: {e}");
        }
    }

    /// Runs `work` with no flush or prune under way, and none starting until it ends: for
    /// `workspace.delete`, so a batch being written cannot put a deleted workspace's rows
    /// back, nor its numbering.
    pub async fn hold<T>(&self, work: impl Future<Output = T>) -> T {
        let _busy = self.busy.lock().await;
        work.await
    }

    /// Applies `workspace`'s retention now (after it changed).
    pub async fn prune(&self, workspace: &WorkspaceSlug) -> Result<u64, StoreError> {
        let _busy = self.busy.lock().await;
        self.log
            .prune(self.activity.as_ref(), self.store.as_ref(), workspace)
            .await
    }

    async fn prune_all(&self) -> Result<u64, StoreError> {
        let _busy = self.busy.lock().await;
        self.log
            .prune_all(self.activity.as_ref(), self.store.as_ref())
            .await
    }

    /// `activity.usage`: what is queued is written first (a failure is logged), then the store
    /// totals the workspace's entries within `window`, ending now by the log's clock.
    pub async fn usage(
        &self,
        workspace: &WorkspaceSlug,
        plugin: Option<&str>,
        window: UsageWindow,
    ) -> Result<Vec<PluginUsage>, StoreError> {
        self.flush_logged().await;
        let since = window.since(self.log.now());
        self.activity.activity_usage(workspace, plugin, since).await
    }

    /// `activity.list`: what is queued is written first (a failure is logged and the stored
    /// entries answered), then the store answers.
    pub async fn list(
        &self,
        workspace: &WorkspaceSlug,
        filter: &ActivityFilter,
    ) -> Result<Vec<ActivityEntry>, StoreError> {
        self.flush_logged().await;
        self.activity.list_activity(workspace, filter).await
    }
}

/// `papote.read_activity` reads the stored log through the writer, so what is queued is
/// written first, as for `activity.list`.
#[async_trait::async_trait]
impl papote_core::read_activity::ActivityReader for ActivityWriter {
    async fn read(
        &self,
        workspace: &WorkspaceSlug,
        filter: &ActivityFilter,
    ) -> Result<Vec<ActivityEntry>, String> {
        self.list(workspace, filter)
            .await
            .map_err(|e| format!("the Activity log could not be read: {e}"))
    }
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use papote_core::fakes::FakeClock;
    use papote_store_sqlite::SqliteStore;
    use std::time::Duration;

    #[tokio::test]
    async fn no_flush_runs_while_a_deletion_holds_the_writer() {
        let store = Arc::new(SqliteStore::open_in_memory().unwrap());
        let hub = Arc::new(crate::hub::Hub::default());
        let log = Arc::new(ActivityLog::new(Arc::new(FakeClock::default()), hub));
        let writer = Arc::new(ActivityWriter::new(log, store.clone(), store));
        let (go, wait) = tokio::sync::oneshot::channel::<()>();
        let held = writer.clone();
        let deletion = tokio::spawn(async move { held.hold(wait).await });
        tokio::task::yield_now().await;
        let flush = tokio::time::timeout(Duration::from_millis(200), writer.flush()).await;
        assert!(flush.is_err(), "a flush ran during the deletion");
        go.send(()).unwrap();
        deletion.await.unwrap().unwrap();
        writer.flush().await.unwrap();
    }
}
