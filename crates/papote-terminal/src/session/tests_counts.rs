//! The counts of a registry, with real shells: up on a creation, down on a close, running to
//! ended when the program exits by itself, one update for a `close_all`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::tests_real::{LIMIT, create, sessions, shell};
use super::*;
use std::time::Duration;

fn counts(running: usize, ended: usize) -> SessionCounts {
    SessionCounts { running, ended }
}

/// The next value the watch sends, within [`LIMIT`].
async fn next(rx: &mut watch::Receiver<SessionCounts>) -> SessionCounts {
    tokio::time::timeout(LIMIT, rx.changed())
        .await
        .expect("no update came")
        .expect("the registry is gone");
    *rx.borrow_and_update()
}

#[tokio::test]
async fn a_creation_counts_up_and_a_close_counts_down() {
    let sessions = sessions();
    let mut rx = sessions.watch_counts();
    assert_eq!(*rx.borrow_and_update(), counts(0, 0));

    let first = create(&sessions, shell()).await;
    assert_eq!(next(&mut rx).await, counts(1, 0));
    create(&sessions, shell()).await;
    assert_eq!(next(&mut rx).await, counts(2, 0));
    assert_eq!(sessions.counts(), counts(2, 0));

    sessions.close(first.id(), Close::Kill).await.unwrap();
    assert_eq!(next(&mut rx).await, counts(1, 0));
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn a_program_that_exits_moves_from_running_to_ended() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let mut rx = sessions.watch_counts();
    assert_eq!(*rx.borrow_and_update(), counts(1, 0));

    session.write(b"exit 0\r").await.unwrap();
    assert_eq!(next(&mut rx).await, counts(0, 1));

    sessions.close(session.id(), Close::Kill).await.unwrap();
    assert_eq!(next(&mut rx).await, counts(0, 0));
}

#[tokio::test]
async fn closing_all_sends_one_update() {
    let sessions = sessions();
    for _ in 0..3 {
        create(&sessions, shell()).await;
    }
    let mut rx = sessions.watch_counts();
    assert_eq!(*rx.borrow_and_update(), counts(3, 0));

    sessions.close_all(Close::Kill).await;
    assert_eq!(next(&mut rx).await, counts(0, 0));
    // The programs' exits, seen after the close, find nothing left to count.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!rx.has_changed().unwrap(), "a second update was sent");
}

#[tokio::test]
async fn a_dropped_registry_ends_its_watch() {
    let sessions = sessions();
    create(&sessions, shell()).await;
    let mut rx = sessions.watch_counts();
    drop(sessions);
    let ended = tokio::time::timeout(LIMIT, async { while rx.changed().await.is_ok() {} }).await;
    assert!(ended.is_ok(), "the watch outlived its registry");
}

#[tokio::test]
async fn a_session_started_while_all_are_closed_ends_instead_of_joining() {
    let sessions = Arc::new(sessions());
    let starting = {
        let sessions = Arc::clone(&sessions);
        tokio::spawn(async move { sessions.create(shell(), Limits::default()).await })
    };
    // Past the limit check, its shell being started.
    while sessions.lock().starting == 0 {
        tokio::task::yield_now().await;
    }
    sessions.close_all(Close::Kill).await;

    let started = tokio::time::timeout(LIMIT, starting)
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(started, Err(SessionError::Closed)),
        "it joined a closed registry: {:?}",
        started.as_ref().err()
    );
    assert!(sessions.list().is_empty());
    assert_eq!(sessions.counts(), counts(0, 0));
    let later = sessions.create(shell(), Limits::default()).await;
    assert!(matches!(later, Err(SessionError::Closed)));
}
