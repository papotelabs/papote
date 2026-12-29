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
    assert_eq!(
        last_text(&shared),
        "The script's end could not be read: no such child.\n"
    );
}

#[test]
fn an_exit_without_a_code_is_a_signal() {
    let shared = shared();
    shared.finish(&Outcome::Exit(None));
    assert_eq!(
        (shared.info.borrow().state, last_text(&shared)),
        (
            RunState::Failed,
            "The script failed: the system ended it.\n".into()
        )
    );
}

/// The last line of a running run, for each way it can end.
#[test]
fn the_last_line_says_how_a_running_run_ended_in_a_sentence() {
    let cases = [
        (Outcome::Exit(Some(0)), "The script finished.\n"),
        (
            Outcome::Exit(Some(3)),
            "The script failed with exit code 3.\n",
        ),
        (
            Outcome::Exit(Some(-1)),
            "The script failed with exit code -1.\n",
        ),
        (
            Outcome::Exit(None),
            "The script failed: the system ended it.\n",
        ),
        (
            Outcome::WaitFailed("access denied.".into()),
            "The script's end could not be read: access denied.\n",
        ),
        (
            Outcome::WaitFailed(" no such child \n".into()),
            "The script's end could not be read: no such child.\n",
        ),
        (
            Outcome::Lost,
            "Papote lost track of the script before it ended.\n",
        ),
    ];
    for (outcome, line) in cases {
        let shared = shared();
        shared.finish(&outcome);
        assert_eq!(last_text(&shared), line);
    }
}

/// A run stopped says so whatever the program then did: no exit code, no failure.
#[test]
fn a_stopped_run_says_it_was_stopped_whatever_its_end() {
    for outcome in [
        Outcome::Exit(Some(0)),
        Outcome::Exit(Some(1)),
        Outcome::Exit(None),
        Outcome::WaitFailed("no such child".into()),
        Outcome::Lost,
    ] {
        let shared = shared();
        shared.info.send_modify(|i| i.state = i.state.on_stop());
        shared.finish(&outcome);
        assert_eq!(shared.info.borrow().state, RunState::Stopped);
        assert_eq!(last_text(&shared), "The script was stopped.\n");
    }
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
    assert_eq!(
        last_text(&shared),
        "Papote lost track of the script before it ended.\n"
    );
}
