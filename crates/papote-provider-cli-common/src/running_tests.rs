//! The registry of running segments: registered with no process, then holding one, killed by the
//! segment, by the purge of its conversation, or by dropping the tree.

use super::*;
use papote_process::{Spec, spawn};

const A: &str = "c_00000000000000000000000000";
const B: &str = "c_00000000000000000000000001";

fn conv(id: &str) -> ConversationId {
    ConversationId::parse(id).unwrap()
}

/// A process that outlives the test unless it is killed.
fn sleeper() -> Supervised {
    let spec = if cfg!(windows) {
        Spec::new("ping.exe").args(["-n", "60", "127.0.0.1"])
    } else {
        Spec::new("sleep").args(["60"])
    };
    spawn(&spec).unwrap()
}

#[tokio::test]
async fn a_segment_is_counted_from_its_registration_to_the_drop_of_its_tree() {
    let running = Arc::new(Running::default());
    assert_eq!(running.count(), 0);
    let first = running.add(conv(A));
    let second = running.add(conv(B));
    assert_eq!(running.count(), 2);
    assert!(!first.holds(), "no process yet");
    drop(first);
    assert_eq!(running.count(), 1);
    drop(second);
    assert_eq!(running.count(), 0);
}

#[tokio::test]
async fn a_held_process_is_taken_once_and_killed_on_demand() {
    let running = Arc::new(Running::default());
    let tree = running.add(conv(A));
    tree.hold(sleeper());
    assert!(tree.holds());
    assert!(tree.take().is_some());
    assert!(!tree.holds());
    assert!(tree.take().is_none(), "taken once");

    tree.hold(sleeper());
    tree.kill();
    assert!(!tree.holds());
    tree.kill();
}

#[tokio::test]
async fn ending_a_conversation_kills_its_segments_only() {
    let running = Arc::new(Running::default());
    let mine = running.add(conv(A));
    let other = running.add(conv(B));
    let idle = running.add(conv(A));
    mine.hold(sleeper());
    other.hold(sleeper());
    // `idle` has no process: it is found, and there is nothing to kill.
    assert_eq!(running.end_conversation(&conv(A)), 2);
    assert!(!mine.holds());
    assert!(other.holds());
    assert!(!idle.holds());
    assert_eq!(running.end_conversation(&conv(A)), 2, "still registered");
    assert_eq!(
        running.end_conversation(&conv("c_00000000000000000000000002")),
        0
    );
}

#[tokio::test]
async fn a_process_given_after_the_purge_is_killed_at_once() {
    let running = Arc::new(Running::default());
    let tree = running.add(conv(A));
    // The purge finds the segment before it has a process.
    assert_eq!(running.end_conversation(&conv(A)), 1);
    tree.hold(sleeper());
    assert!(!tree.holds(), "killed, not held");
    assert!(tree.take().is_none());
}

#[tokio::test]
async fn the_files_of_a_registered_run_are_owned_until_its_tree_drops() {
    let running = Arc::new(Running::default());
    let tree = running.add_run(conv(A), "r_one");
    let _anonymous = running.add(conv(B));
    assert!(running.owns_file("r_one.json"));
    assert!(running.owns_file("r_one.instructions.md"));
    assert!(
        !running.owns_file("r_one"),
        "a run's files have an extension"
    );
    assert!(!running.owns_file("r_onex.json"));
    assert!(
        !running.owns_file(".json"),
        "a segment with no run owns none"
    );
    drop(tree);
    assert!(!running.owns_file("r_one.json"));
}

#[tokio::test]
async fn dropping_a_tree_kills_its_process_and_leaves_the_registry() {
    let running = Arc::new(Running::default());
    let tree = running.add(conv(A));
    tree.hold(sleeper());
    drop(tree);
    assert_eq!(running.count(), 0);
    assert_eq!(running.end_conversation(&conv(A)), 0);
}
