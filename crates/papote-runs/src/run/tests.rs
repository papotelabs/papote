//! The end of a run's record, with no process.
#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::*;
use papote_core::fakes::FakeClock;
use papote_core::time::Timestamp;

fn shared() -> Arc<Shared> {
    let info = RunInfo {
        id: ScriptRunId::parse("x_01JD3X9A2K0000000000000000").expect("a valid id"),
        script: "dev".into(),
        owner: Owner::Person,
        state: RunState::Running,
        pid: None,
        started_at: Timestamp(1),
        ended_at: None,
        exit_code: None,
        log_bytes: 0,
        dropped: 0,
        stopped_by: None,
    };
    Arc::new(Shared {
        cwd: PathBuf::new(),
        ring: Mutex::new(LogRing::new(1024)),
        info: watch::channel(info).0,
        stop: watch::channel(false).0,
        clock: Arc::new(FakeClock::default()),
    })
}

fn last_text(shared: &Shared) -> String {
    let read = shared.ring().read(0, usize::MAX);
    read.chunks
        .last()
        .map(|c| c.text.clone())
        .unwrap_or_default()
}

#[test]
fn a_failed_wait_is_not_reported_as_a_signal() {
    let shared = shared();
    shared.finish(&Outcome::WaitFailed("no such child".into()));
    let info = shared.info.borrow().clone();
    assert_eq!((info.state, info.exit_code), (RunState::Failed, None));
    let last = last_text(&shared);
    assert!(
        last.contains("waiting for the program failed: no such child"),
        "{last}"
    );
    assert!(!last.contains("signal"), "{last}");
}

#[test]
fn an_exit_without_a_code_is_a_signal() {
    let shared = shared();
    shared.finish(&Outcome::Exit(None));
    assert_eq!(last_text(&shared), "failed, ended by a signal\n");
}

#[test]
fn a_run_ends_once() {
    let shared = shared();
    shared.finish(&Outcome::Exit(Some(0)));
    shared.finish(&Outcome::Lost);
    assert_eq!(shared.info.borrow().state, RunState::Succeeded);
    assert_eq!(shared.ring().read(0, usize::MAX).chunks.len(), 1);
}

#[tokio::test]
async fn a_lost_supervising_task_still_ends_the_run() {
    let shared = shared();
    let run = Run {
        shared: Arc::clone(&shared),
    };
    // A task that panics before it can end the record: its guard does.
    let task = tokio::spawn({
        let shared = Arc::clone(&shared);
        async move {
            let _end = EndOnDrop(shared);
            panic!("the supervising task is lost");
        }
    });
    assert!(task.await.is_err());
    let info = tokio::time::timeout(Duration::from_secs(10), run.ended())
        .await
        .expect("ended() returns");
    assert_eq!(info.state, RunState::Failed);
    assert!(last_text(&shared).contains("lost"));
}
