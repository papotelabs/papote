//! The session's reader on a terminal that a background job keeps open: it stops when the
//! session is closed, and lets the session's state go.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::super::tests::new_session;
use super::*;
use tokio::io::AsyncWriteExt;

#[tokio::test]
async fn a_closed_session_s_reader_stops_though_a_job_keeps_the_terminal_open() {
    let shared = Arc::new(Shared::new(State::new(
        &new_session(vec!["sh".into()]),
        Limits::default(),
    )));
    let state = Arc::downgrade(&shared);
    // `job` is the terminal's other end, held open as a `nohup` job outside the killed group
    // holds it on Unix: the reader never meets the end of the output.
    let (mut job, terminal) = tokio::io::duplex(1024);
    let (answers, _owed) = mpsc::channel(16);
    let (done, _output_ended) = oneshot::channel();
    let (closing, closed) = oneshot::channel();
    let reader = tokio::spawn(read_output(terminal, shared, answers, done, closed));

    job.write_all(b"still running\r\n").await.unwrap();
    let applied = async {
        while state.upgrade().unwrap().lock().log.end() == 0 {
            tokio::task::yield_now().await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), applied)
        .await
        .expect("the job's output is read while the session is open");

    drop(closing);
    tokio::time::timeout(Duration::from_secs(5), reader)
        .await
        .expect("the reader stops once the session is closed")
        .unwrap();
    assert!(state.upgrade().is_none(), "the session's state is freed");
    // The job still runs and still holds its end.
    job.write_all(b"after the close\r\n").await.ok();
}
