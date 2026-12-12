//! The forwarding of the counts, without a process: what is sent and when it stops.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use std::sync::Mutex;
use std::time::Duration;

fn counts(running: usize, ended: usize) -> SessionCounts {
    SessionCounts { running, ended }
}

type Sent = Arc<Mutex<Vec<SessionCounts>>>;

/// Forwards `rx` in a task, recording what is sent.
fn spawn(
    rx: watch::Receiver<SessionCounts>,
    gone: watch::Receiver<bool>,
) -> (Sent, tokio::task::JoinHandle<()>) {
    let sent = Sent::default();
    let record = sent.clone();
    let task = tokio::spawn(forward(rx, gone, move |c| {
        record.lock().unwrap().push(c);
        true
    }));
    (sent, task)
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(50)).await;
}

#[test]
fn the_params_name_the_version_and_both_counts() {
    assert_eq!(
        params(counts(2, 1)),
        json!({ "v": 1, "running": 2, "ended": 1 })
    );
}

#[tokio::test]
async fn the_counts_now_go_first_then_each_change_a_burst_merged() {
    let (tx, rx) = watch::channel(counts(2, 0));
    let (_alive, gone) = watch::channel(false);
    let (sent, _task) = spawn(rx, gone);
    settle().await;
    assert_eq!(*sent.lock().unwrap(), [counts(2, 0)]);

    // Three changes before the task runs again: one notification, the last.
    tx.send_replace(counts(1, 0));
    tx.send_replace(counts(0, 1));
    tx.send_replace(counts(0, 0));
    settle().await;
    assert_eq!(*sent.lock().unwrap(), [counts(2, 0), counts(0, 0)]);
}

#[tokio::test]
async fn it_ends_with_the_process() {
    let (_tx, rx) = watch::channel(counts(0, 0));
    let (alive, gone) = watch::channel(false);
    let (_sent, task) = spawn(rx, gone);
    alive.send_replace(true);
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("still forwarding")
        .unwrap();
}

#[tokio::test]
async fn it_ends_with_the_registry() {
    let (tx, rx) = watch::channel(counts(0, 0));
    let (_alive, gone) = watch::channel(false);
    let (_sent, task) = spawn(rx, gone);
    drop(tx);
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("still forwarding")
        .unwrap();
}

#[tokio::test]
async fn it_ends_when_the_client_was_dropped() {
    let (_tx, rx) = watch::channel(counts(0, 0));
    let (_alive, gone) = watch::channel(false);
    let task = tokio::spawn(forward(rx, gone, |_| false));
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("still forwarding")
        .unwrap();
}
