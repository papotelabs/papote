//! A table ended by `stop_all` while a start is in flight.
#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use crate::{Limits, NewRun, Owner, RunError, Runs};
use papote_core::fakes::{CountingIds, FakeClock};
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::task::Poll;

fn table() -> Runs {
    Runs::new(
        Arc::new(CountingIds::default()),
        Arc::new(FakeClock::default()),
    )
}

fn long(workspace: &Path) -> NewRun {
    let (program, args) = if cfg!(windows) {
        // Its full path: a run's `PATH` may not hold the system folder.
        let cmd = std::env::var("ComSpec").unwrap_or_else(|_| "cmd".into());
        (cmd, vec!["/d", "/s", "/c", "ping -n 30 127.0.0.1 >nul"])
    } else {
        ("sh".to_owned(), vec!["-c", "sleep 30"])
    };
    NewRun {
        script: "dev".into(),
        program,
        args: args.into_iter().map(String::from).collect(),
        cwd: None,
        env: Vec::new(),
        owner: Owner::Person,
        workspace: workspace.to_owned(),
    }
}

#[tokio::test]
async fn a_start_in_flight_when_the_table_ends_is_cancelled() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    let mut start = Box::pin(runs.start(long(ws.path()), Limits::default()));
    // One poll: the place is taken and the program is being looked for.
    std::future::poll_fn(|cx| {
        assert!(
            start.as_mut().poll(cx).is_pending(),
            "the start is in flight"
        );
        Poll::Ready(())
    })
    .await;
    runs.stop_all().await;
    let started = start.await;
    assert!(matches!(started, Err(RunError::Cancelled)));
    assert!(runs.list().is_empty(), "the table holds nothing");
}

#[tokio::test]
async fn a_start_after_the_table_ended_is_refused() {
    let ws = tempfile::tempdir().unwrap();
    let runs = table();
    runs.stop_all().await;
    let started = runs.start(long(ws.path()), Limits::default()).await;
    assert!(matches!(started, Err(RunError::Cancelled)));
}
