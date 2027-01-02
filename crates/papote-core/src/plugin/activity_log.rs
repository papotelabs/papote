//! Activity: what the plugins of a workspace reached or were refused (wiki: Backend design ›
//! Plugin API call, "permissions, dependencies, Activity log"; Plugin sandbox › Refusals and the
//! card, step 2; MVP scope, row 169).
//!
//! Each [`Activity`] the plugin host hands over is numbered and dated here, kept in a ring of the
//! newest [`ACTIVITY_CAPACITY`] per workspace (the topic's live window), published on the topic
//! `workspace/<slug>/activity` as `set ["entries", slot]`, and queued for the
//! [`ActivityStore`], which keeps the whole log within the workspace's retention. The queue is
//! written in batches by [`ActivityLog::flush`], which the server calls on a timer and before
//! `activity.list`: recording never waits on the disk.
//!
//! The ring: each new entry goes to the ring's next slot, which is the array's length while it
//! fills (the `set` appends) and, once full, the slot of its oldest entry (the `set` replaces
//! it). The snapshot (in slot order, not in time order) and the hub's copy never grow past the
//! capacity, using only the `set` op. The shell orders by `number`. At start,
//! [`ActivityLog::load`] seeds each ring with the newest stored entries and resumes numbering.

use super::activity::{Activity, ActivityInterface, ActivityOutcome};
use super::activity_store::{ActivityRetention, ActivityStore};
use super::refused_desk::RefusalDesk;
use crate::ids::WorkspaceSlug;
use crate::store::{Store, StoreError};
use crate::time::{Clock, Timestamp};
use crate::view::{EventSink, PatchOp, Topic};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use ts_rs::TS;

/// Entries kept in memory per workspace for the topic; the oldest leaves the window when a new
/// one comes (it stays in the store).
pub const ACTIVITY_CAPACITY: usize = 1_000;

/// Most entries `activity.list` answers at once.
pub const MAX_LIST: usize = ACTIVITY_CAPACITY;

/// Most entries waiting to be written. Past it (the store failing for a long while) the oldest
/// waiting entries are dropped, not kept in memory without end; they stay in the ring.
pub const MAX_PENDING: usize = 10_000;

/// One use, as the log keeps it: the activity, numbered and dated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityEntry {
    /// 1, 2, 3… per workspace: the order of the entries, and their key. Never reused, across
    /// restarts too (the store keeps each workspace's last number).
    #[ts(type = "number")]
    pub number: u64,
    /// When the core received it.
    pub at: Timestamp,
    /// What it was.
    #[serde(flatten)]
    #[ts(flatten)]
    pub activity: Activity,
}

/// Snapshot of `workspace/<slug>/activity`: the live window, not the whole log
/// (`activity.list` pages through that).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivitySnapshot {
    /// The newest entries, at most `capacity`, **in slot order**, not in time order. Patched
    /// with `set ["entries", slot]`, which appends while the array is shorter than `capacity`
    /// and replaces the oldest entry after.
    pub entries: Vec<ActivityEntry>,
    /// How many entries the window holds.
    pub capacity: u32,
}

/// Which entries `activity.list` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActivityFilter {
    /// Only this plugin's (its id).
    pub plugin: Option<String>,
    /// Only those that ended so.
    pub outcome: Option<ActivityOutcome>,
    /// Only those older than this number (for the next page).
    pub before: Option<u64>,
    /// At most this many; [`MAX_LIST`] when absent or larger.
    pub limit: Option<usize>,
    /// Only those of this interface.
    pub interface: Option<ActivityInterface>,
    /// Only those whose `kind` starts with this text (`git.pull` finds `git.pull-request.merged`).
    pub kind: Option<String>,
    /// Only those for this conversation (its id).
    pub conversation: Option<String>,
    /// Only those recorded at or after this time.
    pub since: Option<Timestamp>,
    /// Only those recorded before this time.
    pub until: Option<Timestamp>,
}

impl ActivityFilter {
    /// The limit to apply: `limit`, at most [`MAX_LIST`].
    pub fn capped_limit(&self) -> usize {
        self.limit.unwrap_or(MAX_LIST).min(MAX_LIST)
    }

    /// Whether `entry` passes every field but `before` and `limit`: the reference the SQLite
    /// query is checked against, and the in-memory store's test.
    pub fn matches(&self, entry: &ActivityEntry) -> bool {
        let a = &entry.activity;
        self.plugin
            .as_deref()
            .is_none_or(|p| a.plugin.as_str() == p)
            && self.outcome.is_none_or(|o| a.outcome == o)
            && self.interface.is_none_or(|i| a.interface == i)
            && self
                .kind
                .as_deref()
                .is_none_or(|k| a.kind.as_deref().is_some_and(|own| own.starts_with(k)))
            && self
                .conversation
                .as_deref()
                .is_none_or(|c| a.conversation.as_deref() == Some(c))
            && self.since.is_none_or(|t| entry.at >= t)
            && self.until.is_none_or(|t| entry.at < t)
    }
}

/// What a [`ActivityLog::flush`] did, for the server's log.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlushReport {
    /// Entries written.
    pub written: usize,
    /// Entries removed by retention.
    pub pruned: u64,
    /// Entries dropped unwritten since the last flush (the queue was full).
    pub dropped: u64,
}

#[derive(Default)]
struct Ring {
    /// In slot order, as the snapshot.
    entries: Vec<ActivityEntry>,
    /// The slot the next entry goes to.
    next: usize,
    /// The last number given.
    last: u64,
}

#[derive(Default)]
struct State {
    rings: HashMap<WorkspaceSlug, Ring>,
    /// Recorded, not yet written, oldest first.
    pending: VecDeque<ActivityEntry>,
    dropped: u64,
    /// The workspaces forgotten since the last flush took its batch: what of them that batch
    /// holds must not stay in the store, nor go back in the queue.
    forgotten: BTreeSet<WorkspaceSlug>,
}

impl State {
    fn queue(&mut self, entry: ActivityEntry) {
        if self.pending.len() >= MAX_PENDING {
            self.pending.pop_front();
            self.dropped += 1;
        }
        self.pending.push_back(entry);
    }
}

/// The log of every workspace. Shared by the sink that feeds it, the methods that read it and
/// the server's writer.
pub struct ActivityLog {
    clock: Arc<dyn Clock>,
    sink: Arc<dyn EventSink>,
    capacity: usize,
    state: Mutex<State>,
}

impl ActivityLog {
    /// The time by the log's clock: what its entries are dated by, so a window of time over
    /// them (`activity.usage`) ends at the same now.
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// A log keeping [`ACTIVITY_CAPACITY`] entries per workspace in memory, dated by `clock`,
    /// published to `sink` (the hub).
    pub fn new(clock: Arc<dyn Clock>, sink: Arc<dyn EventSink>) -> Self {
        Self::with_capacity(clock, sink, ACTIVITY_CAPACITY)
    }

    /// As [`ActivityLog::new`], keeping `capacity` entries (at least 1) in memory.
    pub fn with_capacity(clock: Arc<dyn Clock>, sink: Arc<dyn EventSink>, capacity: usize) -> Self {
        Self {
            clock,
            sink,
            capacity: capacity.max(1),
            state: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock leaves the state whole: each change is one push or
        // one replace.
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Seeds the rings from `store`: each workspace's newest entries and its last number, so
    /// numbering resumes after it. Call once at start, before anything is recorded; a ring that
    /// already holds entries keeps them (only its last number is raised).
    pub async fn load(&self, store: &dyn ActivityStore) -> Result<(), StoreError> {
        let filter = ActivityFilter {
            limit: Some(self.capacity),
            ..Default::default()
        };
        for (workspace, last) in store.activity_last_numbers().await? {
            let mut newest = store.list_activity(&workspace, &filter).await?;
            newest.truncate(self.capacity);
            newest.reverse();
            let mut state = self.lock();
            let ring = state.rings.entry(workspace).or_default();
            ring.last = ring.last.max(last);
            if ring.entries.is_empty() {
                ring.next = newest.len() % self.capacity;
                ring.entries = newest;
            }
        }
        Ok(())
    }

    /// Numbers, dates, keeps and publishes `activity`, and queues it for the store. The publish
    /// happens under the log's lock, so patches of one workspace go out in `number` order and a
    /// snapshot taken meanwhile holds either both the entry and its patch's effect or neither.
    pub fn record(&self, activity: Activity) -> ActivityEntry {
        let mut state = self.lock();
        let ring = state.rings.entry(activity.workspace.clone()).or_default();
        ring.last += 1;
        let entry = ActivityEntry {
            number: ring.last,
            at: self.clock.now(),
            activity,
        };
        let slot = ring.next;
        if slot < ring.entries.len() {
            ring.entries[slot] = entry.clone();
        } else {
            ring.entries.push(entry.clone());
        }
        ring.next = (slot + 1) % self.capacity;
        let topic = Topic::Activity(entry.activity.workspace.clone());
        self.sink.publish(
            &topic,
            vec![PatchOp::set(crate::path!["entries", slot], &entry)],
        );
        state.queue(entry.clone());
        entry
    }

    /// The topic's snapshot; empty for a workspace with no activity yet.
    pub fn snapshot(&self, workspace: &WorkspaceSlug) -> ActivitySnapshot {
        let entries = self
            .lock()
            .rings
            .get(workspace)
            .map(|r| r.entries.clone())
            .unwrap_or_default();
        ActivitySnapshot {
            entries,
            capacity: u32::try_from(self.capacity).unwrap_or(u32::MAX),
        }
    }

    /// Forgets a deleted workspace (`workspace.delete`): its window, its numbering and its
    /// entries not yet written, so nothing of it reaches the store after its rows went, and a
    /// workspace created later with the same slug starts empty, numbered from 1. A batch being
    /// written meanwhile ([`ActivityLog::flush`]) has what it wrote of the workspace removed
    /// after, and nothing of it queued again; the store still keeps the last number that batch
    /// gave, which a restart resumes from unless the deletion waits for the flush under way.
    pub fn forget(&self, workspace: &WorkspaceSlug) {
        let mut state = self.lock();
        state.rings.remove(workspace);
        state.pending.retain(|e| &e.activity.workspace != workspace);
        state.forgotten.insert(workspace.clone());
    }

    /// How many entries wait to be written.
    pub fn pending(&self) -> usize {
        self.lock().pending.len()
    }

    /// Writes the waiting entries to `activity` in one batch, then prunes each workspace they
    /// belong to by its retention (read from `store`). On a failed write the entries go back to
    /// the front of the queue for the next flush. The caller runs one flush at a time: two at
    /// once could leave a `list` that follows the first missing what the second holds.
    pub async fn flush(
        &self,
        activity: &dyn ActivityStore,
        store: &dyn Store,
    ) -> Result<FlushReport, StoreError> {
        let (batch, dropped) = {
            let mut state = self.lock();
            let mut batch: Vec<ActivityEntry> = state.pending.drain(..).collect();
            // Whatever reached the queue about a secret conversation is never written.
            batch.retain(|e| {
                !e.activity.conversation.as_deref().is_some_and(|id| {
                    crate::ids::ConversationId::parse(id).is_ok_and(|id| store.is_secret(&id))
                })
            });
            state.forgotten.clear();
            (batch, std::mem::take(&mut state.dropped))
        };
        let mut report = FlushReport {
            dropped,
            ..Default::default()
        };
        if batch.is_empty() {
            return Ok(report);
        }
        if let Err(e) = activity.append_activity(&batch).await {
            self.requeue(batch, dropped);
            return Err(e);
        }
        report.written = batch.len();
        let touched: BTreeSet<&WorkspaceSlug> =
            batch.iter().map(|e| &e.activity.workspace).collect();
        for workspace in touched {
            let forgotten = self.lock().forgotten.contains(workspace);
            report.pruned += if forgotten {
                // Deleted while the batch was written: its rows went before these came.
                activity
                    .prune_activity(workspace, Timestamp(i64::MAX), 0)
                    .await?
            } else {
                self.prune(activity, store, workspace).await?
            };
        }
        Ok(report)
    }

    /// Removes what `workspace`'s retention no longer keeps (its settings, or the defaults for
    /// a workspace the store does not know). Returns how many went.
    pub async fn prune(
        &self,
        activity: &dyn ActivityStore,
        store: &dyn Store,
        workspace: &WorkspaceSlug,
    ) -> Result<u64, StoreError> {
        let retention = store
            .workspace(workspace)
            .await?
            .map(|w| ActivityRetention::of(&w.settings))
            .unwrap_or_default();
        let now: Timestamp = self.clock.now();
        activity
            .prune_activity(
                workspace,
                retention.cutoff(now),
                u64::from(retention.max_entries),
            )
            .await
    }

    /// [`ActivityLog::prune`] for every workspace that has a log: at start and now and then,
    /// so that age applies to a workspace whose plugins have gone quiet.
    pub async fn prune_all(
        &self,
        activity: &dyn ActivityStore,
        store: &dyn Store,
    ) -> Result<u64, StoreError> {
        let mut pruned = 0;
        for workspace in activity.activity_last_numbers().await?.keys() {
            pruned += self.prune(activity, store, workspace).await?;
        }
        Ok(pruned)
    }

    fn requeue(&self, batch: Vec<ActivityEntry>, dropped: u64) {
        let mut state = self.lock();
        state.dropped += dropped;
        let newer = std::mem::take(&mut state.pending);
        let gone = std::mem::take(&mut state.forgotten);
        let kept = batch
            .into_iter()
            .filter(|e| !gone.contains(&e.activity.workspace));
        for entry in kept.chain(newer) {
            state.queue(entry);
        }
        state.forgotten = gone;
    }
}

/// The plugin host's event sink: activities go to the [`ActivityLog`] (which publishes them)
/// and, when given, to the [`RefusalDesk`] of the `permission-refused` card;
/// everything else to `inner` unchanged.
pub struct ActivitySink {
    inner: Arc<dyn EventSink>,
    log: Arc<ActivityLog>,
    refusals: Option<Arc<RefusalDesk>>,
}

impl ActivitySink {
    /// Passes to `inner`, records in `log`.
    pub fn new(inner: Arc<dyn EventSink>, log: Arc<ActivityLog>) -> Self {
        Self {
            inner,
            log,
            refusals: None,
        }
    }

    /// Also hands every activity to `desk`, which keeps the refusals of tool calls for their
    /// turn and notices the others: the engine's ([`crate::engine::Engine::with_refusal_desk`]).
    pub fn with_refusals(mut self, desk: Arc<RefusalDesk>) -> Self {
        self.refusals = Some(desk);
        self
    }
}

impl EventSink for ActivitySink {
    fn publish(&self, topic: &Topic, ops: Vec<PatchOp>) {
        self.inner.publish(topic, ops);
    }

    fn gone(&self, topic: &Topic) {
        self.inner.gone(topic);
    }

    fn plugin_event(&self, event: crate::plugin::event::PluginEvent) {
        self.inner.plugin_event(event);
    }

    fn plugin_activity(&self, activity: Activity) {
        // The desk first: a refusal is attributed before the call's answer is read.
        if let Some(desk) = &self.refusals {
            desk.report(&activity);
        }
        self.log.record(activity);
    }

    fn notice(&self, notice: crate::view::Notice) {
        self.inner.notice(notice);
    }

    fn links_changed(&self, event: crate::plugin::links_changed::LinksChanged) {
        self.inner.links_changed(event);
    }
}

#[cfg(test)]
#[path = "activity_log_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "activity_persist_tests.rs"]
mod persist_tests;
