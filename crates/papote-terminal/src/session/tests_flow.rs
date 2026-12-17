//! Flow control on a real terminal: a seat that does not ack stops the reader once 1 MiB is
//! un-acked, and its acks (or its leaving) let the reader go on, with nothing lost.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::tests_real::{LIMIT, create, sessions, shell, wait_log};
use super::*;
use std::time::Duration;

/// A file of about 4 MiB of numbered lines ending with `END-OF-FLOOD`, and the command that
/// prints it.
fn flood() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flood.txt");
    let mut text = String::new();
    for n in 0..80_000 {
        text.push_str(&format!(
            "flood line {n:06} ........................................\n"
        ));
    }
    text.push_str("END-OF-FLOOD\n");
    std::fs::write(&path, text).unwrap();
    let print = if cfg!(windows) { "type" } else { "cat" };
    let command = format!("{print} \"{}\"\r", path.display());
    (dir, command)
}

fn end(session: &Session) -> u64 {
    session.shared().lock().ring.end()
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let waited = tokio::time::timeout(LIMIT, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "timed out waiting for {what}");
}

#[tokio::test]
async fn a_seat_that_does_not_ack_stops_the_reader_and_its_acks_resume_it() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let seat = session.seat();
    let attach = seat.attach(None);
    let (_dir, print) = flood();
    seat.input(print.as_bytes()).await.unwrap();

    until("the reader to stop", || session.reading_paused()).await;
    let stopped_at = end(&session);
    // Past either limit: 1 MiB, or 256 messages when the chunks are small (ConPTY on a slow
    // machine hands `type`'s output over a few KiB at a time).
    let messages = session.shared().lock().flow.most_unacked_messages();
    assert!(
        stopped_at - attach.seq > FLOW_PAUSE_BYTES || messages > FLOW_PAUSE_MESSAGES,
        "{} bytes in {messages} messages",
        stopped_at - attach.seq
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(end(&session), stopped_at, "nothing is read while paused");
    assert!(!session.read_since(0).text.contains("END-OF-FLOOD"));

    // Acked to the end, it reads on; each pause is ended by the next ack.
    let session_ = Arc::clone(&session);
    until("the whole flood", move || {
        seat.ack(end(&session_));
        session_.read_since(0).text.contains("END-OF-FLOOD")
    })
    .await;
    wait_log(&session, 0, "END-OF-FLOOD").await;
    assert!(!session.reading_paused());
}

#[tokio::test]
async fn a_seat_that_leaves_lets_the_reader_go() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let seat = session.seat();
    let _attach = seat.attach(None);
    let (_dir, print) = flood();
    seat.input(print.as_bytes()).await.unwrap();
    until("the reader to stop", || session.reading_paused()).await;
    drop(seat);
    assert!(!session.reading_paused());
    wait_log(&session, 0, "END-OF-FLOOD").await;
}

#[tokio::test]
async fn a_replay_counts_from_its_start() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    session.write(b"echo hello\r").await.unwrap();
    wait_log(&session, 0, "hello\n").await;
    let seat = session.seat();
    let attach = seat.attach(Some(0));
    let AttachStart::Replay(bytes) = &attach.start else {
        panic!("the ring holds offset 0");
    };
    assert_eq!(bytes.len() as u64, attach.seq);
    assert!(!session.reading_paused(), "far under the limit");
}

/// A window that stopped acking (a background tab runs no animation frames) holds the reader;
/// a close must still end the session and its whole tree, within the hang-up's grace, and not
/// wait for the widget.
async fn a_close_ends_a_paused_session_and_its_tree(how: Close) {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let seat = session.seat();
    let _attach = seat.attach(None);
    let (dir, print) = flood();
    let ticks = dir.path().join("ticks.txt");
    // A child that writes a tick about every 200 ms to 1 s, beside the flood that stalls.
    let line = if cfg!(windows) {
        let tick = dir.path().join("tick.cmd");
        let script = format!(
            "@echo off\r\nfor /L %%i in (1,1,600) do ((echo tick)>>\"{}\" & ping -n 2 127.0.0.1 >nul)\r\n",
            ticks.display()
        );
        tokio::fs::write(&tick, script).await.unwrap();
        format!("start /b \"\" \"{}\" & {print}", tick.display())
    } else {
        // In a shell of its own, without job control, so the ticker shares the flood's group.
        format!(
            "sh -c '(while :; do echo x >> \"{}\"; sleep 0.2; done) & {}'\r",
            ticks.display(),
            print.trim_end_matches('\r')
        )
    };
    seat.input(line.as_bytes()).await.unwrap();
    until("the ticker to start", || ticks.exists()).await;
    until("the reader to stop", || session.reading_paused()).await;

    let bound = super::run::HANGUP_GRACE + Duration::from_secs(5);
    tokio::time::timeout(bound, sessions.close(session.id(), how))
        .await
        .expect("the close finishes though no widget acks")
        .unwrap();
    assert!(matches!(session.state(), SessionState::Ended { .. }));
    let len = tokio::fs::metadata(&ticks).await.unwrap().len();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        tokio::fs::metadata(&ticks).await.unwrap().len(),
        len,
        "nothing of the tree writes any more"
    );
    drop(seat);
}

#[tokio::test]
async fn a_hang_up_close_ends_a_session_whose_reader_is_paused() {
    a_close_ends_a_paused_session_and_its_tree(Close::HangUp).await;
}

#[tokio::test]
async fn a_forced_close_ends_a_session_whose_reader_is_paused() {
    a_close_ends_a_paused_session_and_its_tree(Close::Kill).await;
}
