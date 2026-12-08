// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

//! The log over its store: batched writes, a restart that resumes numbering and reseeds the
//! window, retention by age and by count, a failed write kept for the next flush, and listing.

use super::*;
use crate::conversation::{Workspace, WorkspaceSettings};
use crate::fakes::{FakeClock, MemoryStore, RecordingSink, block_on};
use crate::plugin::activity::ActivityInterface;
use crate::plugin::activity_fake::MemoryActivityStore;
use crate::plugin::names::PluginId;
use crate::store::{ChangeSet, Store};

const DAY: i64 = 24 * 60 * 60 * 1_000;

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).unwrap()
}

fn use_of(workspace: &str, plugin: &str, outcome: ActivityOutcome) -> Activity {
    Activity::one(
        ws(workspace),
        PluginId::parse(plugin).unwrap(),
        ActivityInterface::Http,
        "https://example.org:443/".into(),
        outcome,
        0,
        None,
    )
}

struct World {
    clock: Arc<FakeClock>,
    sink: Arc<RecordingSink>,
    activity: Arc<MemoryActivityStore>,
    store: Arc<MemoryStore>,
}

impl World {
    fn new(settings: WorkspaceSettings) -> Self {
        let store = Arc::new(MemoryStore::default());
        let dev = Workspace {
            slug: ws("dev"),
            name: "Dev".into(),
            settings,
            folder: None,
            avatar: None,
        };
        block_on(store.commit(ChangeSet {
            workspaces: vec![dev],
            ..Default::default()
        }))
        .unwrap();
        Self {
            clock: Arc::new(FakeClock::default()),
            sink: Arc::new(RecordingSink::default()),
            activity: Arc::new(MemoryActivityStore::default()),
            store,
        }
    }

    /// A log over the world's stores, as a fresh start of the server makes it.
    fn start(&self, capacity: usize) -> ActivityLog {
        let log = ActivityLog::with_capacity(self.clock.clone(), self.sink.clone(), capacity);
        block_on(log.load(self.activity.as_ref())).unwrap();
        log
    }

    fn flush(&self, log: &ActivityLog) -> FlushReport {
        block_on(log.flush(self.activity.as_ref(), self.store.as_ref())).unwrap()
    }

    fn list(&self, filter: ActivityFilter) -> Vec<u64> {
        block_on(self.activity.list_activity(&ws("dev"), &filter))
            .unwrap()
            .iter()
            .map(|e| e.number)
            .collect()
    }
}

#[test]
fn entries_are_queued_and_written_in_one_batch() {
    let w = World::new(WorkspaceSettings::default());
    let log = w.start(10);
    for _ in 0..5 {
        log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    }
    assert_eq!(w.activity.appends(), 0, "recording never writes");
    assert_eq!(log.pending(), 5);
    let report = w.flush(&log);
    assert_eq!((report.written, report.pruned), (5, 0));
    assert_eq!(w.activity.appends(), 1, "one batch");
    assert_eq!(log.pending(), 0);
    assert_eq!(w.list(ActivityFilter::default()), vec![5, 4, 3, 2, 1]);
    // Nothing waiting: nothing written.
    w.flush(&log);
    assert_eq!(w.activity.appends(), 1);
}

#[test]
fn a_restart_resumes_numbering_and_seeds_the_window() {
    let w = World::new(WorkspaceSettings::default());
    let first = w.start(3);
    for _ in 0..5 {
        first.record(use_of("dev", "git", ActivityOutcome::Allowed));
    }
    w.flush(&first);
    drop(first);

    let second = w.start(3);
    // The window holds the newest 3 in slot order, oldest first, and fills on from there.
    let numbers = |log: &ActivityLog| -> Vec<u64> {
        log.snapshot(&ws("dev"))
            .entries
            .iter()
            .map(|e| e.number)
            .collect()
    };
    assert_eq!(numbers(&second), vec![3, 4, 5]);
    let next = second.record(use_of("dev", "git", ActivityOutcome::Allowed));
    assert_eq!(next.number, 6, "numbering continues");
    assert_eq!(
        numbers(&second),
        vec![6, 4, 5],
        "the oldest slot is replaced"
    );
    let (topic, op) = w.sink.ops().pop().unwrap();
    assert_eq!(topic, Topic::Activity(ws("dev")));
    let PatchOp::Set { path, .. } = op else {
        panic!("a set")
    };
    assert_eq!(path, crate::path!["entries", 0usize]);

    // A window seeded with fewer than its capacity appends.
    let w = World::new(WorkspaceSettings::default());
    let first = w.start(10);
    first.record(use_of("dev", "git", ActivityOutcome::Allowed));
    w.flush(&first);
    let second = w.start(10);
    second.record(use_of("dev", "git", ActivityOutcome::Allowed));
    assert_eq!(numbers(&second), vec![1, 2]);
}

#[test]
fn numbering_continues_after_every_entry_was_pruned() {
    let w = World::new(WorkspaceSettings {
        activity_keep_days: 1,
        ..Default::default()
    });
    let first = w.start(10);
    first.record(use_of("dev", "git", ActivityOutcome::Allowed));
    first.record(use_of("dev", "git", ActivityOutcome::Allowed));
    w.flush(&first);
    w.clock.advance(2 * DAY);
    assert_eq!(
        block_on(first.prune_all(w.activity.as_ref(), w.store.as_ref())).unwrap(),
        2
    );
    assert!(w.list(ActivityFilter::default()).is_empty());

    let second = w.start(10);
    assert!(second.snapshot(&ws("dev")).entries.is_empty());
    assert_eq!(
        second
            .record(use_of("dev", "git", ActivityOutcome::Allowed))
            .number,
        3
    );
}

#[test]
fn retention_by_age_removes_the_old_entries_at_the_next_flush() {
    let w = World::new(WorkspaceSettings {
        activity_keep_days: 2,
        ..Default::default()
    });
    let log = w.start(10);
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    w.flush(&log);
    w.clock.advance(3 * DAY);
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    let report = w.flush(&log);
    assert_eq!(report.pruned, 2);
    assert_eq!(w.activity.numbers(&ws("dev")), vec![3]);
}

#[test]
fn retention_by_count_keeps_the_newest() {
    let w = World::new(WorkspaceSettings {
        activity_max_entries: 1_000,
        ..Default::default()
    });
    let log = w.start(10);
    for _ in 0..1_005 {
        log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    }
    let report = w.flush(&log);
    assert_eq!((report.written, report.pruned), (1_005, 5));
    let kept = w.activity.numbers(&ws("dev"));
    assert_eq!(kept.len(), 1_000);
    assert_eq!((kept[0], kept[999]), (6, 1_005));
}

#[test]
fn a_workspace_the_store_does_not_know_gets_the_default_retention() {
    let w = World::new(WorkspaceSettings::default());
    let log = w.start(10);
    log.record(use_of("gone", "git", ActivityOutcome::Allowed));
    w.flush(&log);
    w.clock.advance(31 * DAY);
    assert_eq!(
        block_on(log.prune_all(w.activity.as_ref(), w.store.as_ref())).unwrap(),
        1
    );
}

#[test]
fn a_failed_write_keeps_the_entries_for_the_next_flush_in_order() {
    let w = World::new(WorkspaceSettings::default());
    let log = w.start(10);
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    w.activity.fail_writes(true);
    assert!(block_on(log.flush(w.activity.as_ref(), w.store.as_ref())).is_err());
    assert_eq!(log.pending(), 1);
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    w.activity.fail_writes(false);
    assert_eq!(w.flush(&log).written, 2);
    assert_eq!(w.list(ActivityFilter::default()), vec![2, 1]);
}

#[test]
fn the_queue_is_bounded_and_says_what_it_dropped() {
    let w = World::new(WorkspaceSettings::default());
    let log = w.start(10);
    for _ in 0..MAX_PENDING + 3 {
        log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    }
    assert_eq!(log.pending(), MAX_PENDING);
    let report = w.flush(&log);
    assert_eq!((report.written, report.dropped), (MAX_PENDING, 3));
    assert_eq!(
        w.list(ActivityFilter::default())[0],
        (MAX_PENDING + 3) as u64
    );
}

#[test]
fn list_is_newest_first_filtered_and_paged() {
    let w = World::new(WorkspaceSettings::default());
    let log = w.start(10);
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    log.record(use_of("dev", "web", ActivityOutcome::Refused));
    log.record(use_of("dev", "git", ActivityOutcome::Refused));
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    log.record(use_of("dev", "git", ActivityOutcome::Failed));
    log.record(use_of("ops", "git", ActivityOutcome::Allowed));
    w.flush(&log);

    assert_eq!(w.list(ActivityFilter::default()), vec![5, 4, 3, 2, 1]);
    let git = ActivityFilter {
        plugin: Some("git".into()),
        ..Default::default()
    };
    assert_eq!(w.list(git.clone()), vec![5, 4, 3, 1]);
    let refused = ActivityFilter {
        outcome: Some(ActivityOutcome::Refused),
        ..Default::default()
    };
    assert_eq!(w.list(refused), vec![3, 2]);
    let page = ActivityFilter {
        before: Some(5),
        limit: Some(2),
        ..git
    };
    assert_eq!(w.list(page), vec![4, 3]);
    let huge = ActivityFilter {
        limit: Some(MAX_LIST * 10),
        ..Default::default()
    };
    assert_eq!(huge.capped_limit(), MAX_LIST);
}

/// The activity store of `w`, through which the workspace `dev` is deleted while a batch is
/// being written: `log` forgets it in the middle of the write, which then fails when `fail`.
struct ForgetMidWrite<'a> {
    inner: &'a MemoryActivityStore,
    log: &'a ActivityLog,
    fail: bool,
}

#[async_trait::async_trait]
impl ActivityStore for ForgetMidWrite<'_> {
    async fn activity_last_numbers(
        &self,
    ) -> Result<std::collections::BTreeMap<WorkspaceSlug, u64>, StoreError> {
        self.inner.activity_last_numbers().await
    }
    async fn append_activity(&self, entries: &[ActivityEntry]) -> Result<(), StoreError> {
        self.log.forget(&ws("dev"));
        if self.fail {
            return Err(StoreError::Backend("the database is locked".into()));
        }
        self.inner.append_activity(entries).await
    }
    async fn list_activity(
        &self,
        workspace: &WorkspaceSlug,
        filter: &ActivityFilter,
    ) -> Result<Vec<ActivityEntry>, StoreError> {
        self.inner.list_activity(workspace, filter).await
    }
    async fn activity_usage(
        &self,
        workspace: &WorkspaceSlug,
        plugin: Option<&str>,
        since: Option<Timestamp>,
    ) -> Result<Vec<crate::plugin::usage::PluginUsage>, StoreError> {
        self.inner.activity_usage(workspace, plugin, since).await
    }
    async fn prune_activity(
        &self,
        workspace: &WorkspaceSlug,
        before: Timestamp,
        keep: u64,
    ) -> Result<u64, StoreError> {
        self.inner.prune_activity(workspace, before, keep).await
    }
}

#[test]
fn a_workspace_forgotten_during_a_write_keeps_nothing_written() {
    let w = World::new(WorkspaceSettings::default());
    let log = w.start(10);
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    log.record(use_of("ops", "git", ActivityOutcome::Allowed));
    let mid = ForgetMidWrite {
        inner: &w.activity,
        log: &log,
        fail: false,
    };
    block_on(log.flush(&mid, w.store.as_ref())).unwrap();
    assert!(
        w.list(ActivityFilter::default()).is_empty(),
        "its rows went"
    );
    assert_eq!(w.activity.numbers(&ws("ops")), [1], "the other's stay");
}

#[test]
fn a_workspace_forgotten_during_a_failed_write_is_not_queued_again() {
    let w = World::new(WorkspaceSettings::default());
    let log = w.start(10);
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    log.record(use_of("ops", "git", ActivityOutcome::Allowed));
    let mid = ForgetMidWrite {
        inner: &w.activity,
        log: &log,
        fail: true,
    };
    assert!(block_on(log.flush(&mid, w.store.as_ref())).is_err());
    assert_eq!(log.pending(), 1, "only the other workspace's entry waits");
    w.flush(&log);
    assert!(w.list(ActivityFilter::default()).is_empty());
    // Forgotten once, not for ever: the next write of a new `dev` is kept.
    log.record(use_of("dev", "git", ActivityOutcome::Allowed));
    w.flush(&log);
    assert_eq!(w.list(ActivityFilter::default()), [1]);
}
