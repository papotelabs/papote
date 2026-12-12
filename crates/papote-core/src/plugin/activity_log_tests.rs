// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::fakes::{FakeClock, RecordingSink};
use crate::plugin::activity::{ActivityInterface, FileAccess};
use crate::plugin::names::PluginId;
use crate::view::apply;
use serde_json::{Value, json};

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).unwrap()
}

fn use_of(workspace: &str, plugin: &str, target: &str, outcome: ActivityOutcome) -> Activity {
    Activity::one(
        ws(workspace),
        PluginId::parse(plugin).unwrap(),
        ActivityInterface::Http,
        target.to_owned(),
        outcome,
        0,
        None,
    )
}

fn log(capacity: usize) -> (ActivityLog, Arc<RecordingSink>) {
    let sink = Arc::new(RecordingSink::default());
    let log = ActivityLog::with_capacity(Arc::new(FakeClock::default()), sink.clone(), capacity);
    (log, sink)
}

/// The hub's copy of the topic: the snapshot of an empty log, with every patch applied.
fn replayed(sink: &RecordingSink, topic: &Topic, capacity: u32) -> Value {
    let mut view = json!({ "entries": [], "capacity": capacity });
    for (t, op) in sink.ops() {
        if &t == topic {
            apply(&mut view, &op).unwrap();
        }
    }
    view
}

#[test]
fn an_activity_is_numbered_dated_kept_and_published() {
    let (log, sink) = log(10);
    let first = log.record(use_of(
        "dev",
        "git",
        "https://a:443/",
        ActivityOutcome::Allowed,
    ));
    let second = log.record(use_of(
        "dev",
        "git",
        "https://b:443/",
        ActivityOutcome::Refused,
    ));
    assert_eq!((first.number, second.number), (1, 2));
    assert!(second.at > first.at);

    let topic = Topic::Activity(ws("dev"));
    let ops = sink.ops();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[1].0, topic);
    let PatchOp::Set { path, value } = &ops[1].1 else {
        panic!("a set")
    };
    assert_eq!(path, &crate::path!["entries", 1usize]);
    // The entry is flat: the activity's fields beside `number` and `at`.
    assert_eq!(value["number"], 2);
    assert_eq!(value["plugin"], "git");
    assert_eq!(value["workspace"], "dev");
    assert_eq!(value["outcome"], "refused");
    assert_eq!(value["count"], 1);
    assert!(value.get("access").is_none());

    let snapshot = log.snapshot(&ws("dev"));
    assert_eq!(snapshot.entries, vec![first, second]);
    assert_eq!(
        serde_json::to_value(&snapshot).unwrap(),
        replayed(&sink, &topic, 10)
    );
}

#[test]
fn the_ring_keeps_the_newest_and_the_patches_build_the_same_snapshot() {
    let (log, sink) = log(3);
    for i in 1..=7 {
        log.record(use_of(
            "dev",
            "git",
            &format!("t{i}"),
            ActivityOutcome::Allowed,
        ));
    }
    let snapshot = log.snapshot(&ws("dev"));
    let numbers: Vec<u64> = snapshot.entries.iter().map(|e| e.number).collect();
    // Slot order: 7 at (7-1)%3 = 0, 5 at 1, 6 at 2.
    assert_eq!(numbers, vec![7, 5, 6]);
    assert_eq!(snapshot.capacity, 3);
    assert_eq!(
        serde_json::to_value(&snapshot).unwrap(),
        replayed(&sink, &Topic::Activity(ws("dev")), 3)
    );
}

#[test]
fn a_snapshot_taken_mid_way_plus_the_later_patches_is_the_final_snapshot() {
    let (log, sink) = log(4);
    for i in 1..=3 {
        log.record(use_of(
            "dev",
            "git",
            &format!("t{i}"),
            ActivityOutcome::Allowed,
        ));
    }
    let mut view = serde_json::to_value(log.snapshot(&ws("dev"))).unwrap();
    let seen = sink.ops().len();
    for i in 4..=9 {
        log.record(use_of(
            "dev",
            "git",
            &format!("t{i}"),
            ActivityOutcome::Allowed,
        ));
    }
    for (_, op) in sink.ops().into_iter().skip(seen) {
        apply(&mut view, &op).unwrap();
    }
    assert_eq!(
        view,
        serde_json::to_value(log.snapshot(&ws("dev"))).unwrap()
    );
}

#[test]
fn workspaces_are_kept_apart() {
    let (log, sink) = log(10);
    log.record(use_of("dev", "git", "a", ActivityOutcome::Allowed));
    let other = log.record(use_of("ops", "git", "b", ActivityOutcome::Allowed));
    assert_eq!(other.number, 1, "numbered per workspace");
    assert_eq!(log.snapshot(&ws("dev")).entries.len(), 1);
    assert_eq!(log.snapshot(&ws("ops")).entries.len(), 1);
    assert!(log.snapshot(&ws("none")).entries.is_empty());
    assert_eq!(sink.ops()[1].0, Topic::Activity(ws("ops")));
}

#[test]
fn the_sink_records_activities_and_passes_the_rest_on() {
    let hub = Arc::new(RecordingSink::default());
    let log = Arc::new(ActivityLog::new(
        Arc::new(FakeClock::default()),
        hub.clone(),
    ));
    let sink = ActivitySink::new(hub.clone(), log.clone());
    let mut file = use_of(
        "dev",
        "git",
        "C:\\proj\\src\\main.rs",
        ActivityOutcome::Allowed,
    );
    file.interface = ActivityInterface::Filesystem;
    file.access = Some(FileAccess::Read);
    sink.plugin_activity(file.clone());
    let plugins = Topic::Plugins(ws("dev"));
    sink.publish(&plugins, vec![PatchOp::set(crate::path!["plugins"], &1)]);

    assert!(hub.activities().is_empty(), "the log takes it, not the hub");
    assert_eq!(log.snapshot(&ws("dev")).entries[0].activity, file);
    let topics: Vec<Topic> = hub.ops().into_iter().map(|(t, _)| t).collect();
    assert_eq!(topics, vec![Topic::Activity(ws("dev")), plugins]);
}

#[test]
fn a_forgotten_workspace_starts_again_empty_and_keeps_nothing_queued() {
    let (log, _sink) = log(10);
    log.record(use_of("dev", "git", "a", ActivityOutcome::Allowed));
    log.record(use_of("ops", "git", "b", ActivityOutcome::Allowed));
    log.forget(&ws("dev"));
    assert!(log.snapshot(&ws("dev")).entries.is_empty());
    assert_eq!(log.pending(), 1, "only the other workspace's entry waits");
    assert_eq!(log.snapshot(&ws("ops")).entries.len(), 1);
    let again = log.record(use_of("dev", "git", "c", ActivityOutcome::Allowed));
    assert_eq!(again.number, 1);
}
