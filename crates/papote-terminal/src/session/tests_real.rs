//! Real sessions: `cmd` on Windows, `/bin/sh` on Unix, started through `papote-process`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::tests::new_session;
use super::*;
use crate::emulator::TermSize;
use papote_core::fakes::CountingIds;
use std::time::Duration;

/// How long a test waits for anything the shell is to show or do.
pub(super) const LIMIT: Duration = Duration::from_secs(20);

#[cfg(windows)]
pub(super) fn shell() -> NewSession {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    new_session(vec![format!(r"{root}\System32\cmd.exe"), "/D".into()])
}

#[cfg(unix)]
pub(super) fn shell() -> NewSession {
    let mut new = new_session(vec!["/bin/sh".into(), "-i".into()]);
    new.profile.env.insert("PS1".into(), "$ ".into());
    new
}

/// The command that prints an environment variable.
fn echo_var(name: &str) -> String {
    if cfg!(windows) {
        format!("echo %{name}%\r")
    } else {
        format!("echo ${name}\r")
    }
}

pub(super) fn sessions() -> Sessions {
    Sessions::new(Arc::new(CountingIds::default()))
}

pub(super) async fn create(sessions: &Sessions, new: NewSession) -> Arc<Session> {
    tokio::time::timeout(LIMIT, sessions.create(new, Limits::default()))
        .await
        .unwrap()
        .unwrap()
}

/// Waits until the stripped log, from `cursor`, holds `needle`; gives the log from there.
pub(super) async fn wait_log(session: &Session, cursor: u64, needle: &str) -> String {
    let found = tokio::time::timeout(LIMIT, async {
        loop {
            let text = session.read_since(cursor).text;
            if text.contains(needle) {
                return text;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    found.unwrap_or_else(|_| panic!("no {needle:?} in {:?}", session.read_since(0).text))
}

#[tokio::test]
async fn a_session_echoes_knows_its_id_and_reports_its_exit() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    assert_eq!(session.state(), SessionState::Running);
    let mut events = session.subscribe();
    session
        .write(echo_var("PAPOTE_TERMINAL_SESSION").as_bytes())
        .await
        .unwrap();
    wait_log(&session, 0, &format!("{}\n", session.id())).await;

    session.write(b"exit 3\r").await.unwrap();
    let code = tokio::time::timeout(LIMIT, session.ended()).await.unwrap();
    assert_eq!(code, Some(3));
    assert_eq!(session.state(), SessionState::Ended { exit_code: Some(3) });
    let last = loop {
        match events.recv().await {
            Ok(SessionEvent::Ended { exit_code }) => break exit_code,
            Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
            Err(e) => panic!("{e}"),
        }
    };
    assert_eq!(last, Some(3), "the end is the stream's last event");
    assert!(matches!(
        session.write(b"x").await,
        Err(SessionError::Ended)
    ));
    assert!(matches!(
        session.resize(TermSize::new(90, 30)).await,
        Err(SessionError::Ended)
    ));
    assert_eq!(
        sessions.list().len(),
        1,
        "an ended session stays until closed"
    );
    let closed = sessions.close(session.id(), Close::HangUp).await.unwrap();
    assert_eq!(closed, Some(3));
    assert!(sessions.list().is_empty());
}

#[tokio::test]
async fn a_sessions_program_is_registered_as_its_own_until_it_exits() {
    use papote_core::process_owners::{ProcessOwner, ProcessOwners};
    let owners = ProcessOwners::new(Arc::new(papote_core::fakes::FakeClock::default()));
    let ws = papote_core::ids::WorkspaceSlug::parse("dev").unwrap();
    let sessions = sessions().with_owners(owners.clone(), ws.clone());
    let conversation = ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
    let mut new = shell();
    new.owner = Owner::Agent {
        conversation: conversation.clone(),
    };
    let session = create(&sessions, new).await;
    let rows: Vec<ProcessOwner> = owners.snapshot().into_iter().map(|r| r.owner).collect();
    let session_id = session.id().clone();
    let expected = ProcessOwner::Terminal {
        session: session_id,
        conversation: Some(conversation),
        workspace: Some(ws),
    };
    assert_eq!(rows, [expected]);
    session.write(b"exit 0\r").await.unwrap();
    tokio::time::timeout(LIMIT, session.ended()).await.unwrap();
    assert!(owners.snapshot().is_empty(), "its row goes when it exits");
}

#[tokio::test]
async fn the_line_log_has_the_text_without_its_colours() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("colours.txt");
    std::fs::write(
        &file,
        "\x1b[31mred-text\x1b[0m and \x1b[1;32mgreen\x1b[0m\r\n",
    )
    .unwrap();
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let show = if cfg!(windows) { "type" } else { "cat" };
    let line = format!("{show} \"{}\"\r", file.display());
    session.write(line.as_bytes()).await.unwrap();
    let log = wait_log(&session, 0, "red-text and green\n").await;
    assert!(!log.contains('\x1b'), "no escape left: {log:?}");
    let Attach { start, .. } = session.attach(Some(0));
    let AttachStart::Replay(raw) = start else {
        panic!("the ring holds the whole output")
    };
    let raw = String::from_utf8_lossy(&raw);
    assert!(raw.contains("\x1b["), "the raw output keeps its sequences");
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn a_widget_resumes_from_the_ring_or_gets_a_snapshot() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    session.write(echo_var("OS").as_bytes()).await.unwrap();
    let first = session.attach(None);
    let AttachStart::Snapshot(snapshot) = &first.start else {
        panic!("a fresh attach gets a snapshot")
    };
    assert!(snapshot.bytes.starts_with(b"\x1bc"));
    assert_eq!(snapshot.size, TermSize::new(80, 25));

    session.write(b"echo resumed-here\r").await.unwrap();
    wait_log(&session, 0, "resumed-here\n").await;
    let again = session.attach(Some(first.seq));
    let AttachStart::Replay(replayed) = again.start else {
        panic!("the ring still holds the first stream's offset")
    };
    // What the first stream received up to the second's start is exactly the replay.
    let mut events = first.events;
    let mut streamed = Vec::new();
    let mut next = first.seq;
    while next < again.seq {
        if let SessionEvent::Output { seq, bytes } = events.recv().await.unwrap() {
            assert_eq!(seq, next, "no gap and nothing twice");
            next += bytes.len() as u64;
            streamed.extend_from_slice(&bytes);
        }
    }
    assert_eq!(streamed, replayed);
    assert!(matches!(
        session.attach(Some(again.seq + 1)).start,
        AttachStart::Snapshot(_)
    ));
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn a_resize_reaches_the_program_and_the_emulator() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let mut events = session.subscribe();
    let size = TermSize::new(132, 40);
    session.resize(size).await.unwrap();
    assert_eq!(session.size(), size);
    let AttachStart::Snapshot(snapshot) = session.attach(None).start else {
        panic!("a snapshot")
    };
    assert_eq!(snapshot.size, size);
    let resized = loop {
        if let SessionEvent::Resized(size) = events.recv().await.unwrap() {
            break size;
        }
    };
    assert_eq!(resized, size);
    if cfg!(windows) {
        session.write(b"mode con\r").await.unwrap();
        let log = wait_log(&session, 0, "Columns:").await;
        let after = log.split("Columns:").nth(1).unwrap_or_default();
        assert!(after.trim_start().starts_with("132"), "{log}");
    } else {
        session.write(b"stty size\r").await.unwrap();
        wait_log(&session, 0, "40 132\n").await;
    }
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn a_close_hangs_up_and_ends_the_whole_tree() {
    let folder = tempfile::tempdir().unwrap();
    let ticks = folder.path().join("ticks.txt");
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    // A loop in the shell whose children write a tick about every 200 ms to 1 s.
    let line = if cfg!(windows) {
        format!(
            "for /L %i in (1,1,600) do @(cmd /D /C echo %i>>\"{}\" & ping -n 2 127.0.0.1 >nul)\r",
            ticks.display()
        )
    } else {
        format!(
            "while :; do echo x >> '{}'; sleep 0.2; done\r",
            ticks.display()
        )
    };
    session.write(line.as_bytes()).await.unwrap();
    tokio::time::timeout(LIMIT, async {
        while !ticks.exists() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the loop has started");

    tokio::time::timeout(LIMIT, sessions.close(session.id(), Close::HangUp))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(session.state(), SessionState::Ended { .. }));
    assert!(matches!(
        sessions.get(session.id()),
        Err(SessionError::NotFound(_))
    ));
    let len = std::fs::metadata(&ticks).unwrap().len();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        std::fs::metadata(&ticks).unwrap().len(),
        len,
        "nothing of the tree writes any more"
    );
}

#[tokio::test]
async fn a_workspace_holds_at_most_its_limit_of_sessions() {
    let sessions = sessions();
    let limits = Limits {
        max_sessions: 2,
        ..Limits::default()
    };
    let mut broken = shell();
    broken.cwd = std::env::temp_dir().join("papote-no-such-folder-for-a-session");
    assert!(sessions.create(broken, limits).await.is_err());
    let one = sessions.create(shell(), limits).await.unwrap();
    let two = sessions.create(shell(), limits).await.unwrap();
    assert!(
        matches!(
            sessions.create(shell(), limits).await,
            Err(SessionError::Limit { max: 2 })
        ),
        "a failed start took no place, and the third is refused"
    );
    let ids: Vec<_> = sessions.list().iter().map(|s| s.id().clone()).collect();
    assert_eq!(ids, [one.id().clone(), two.id().clone()], "oldest first");
    sessions.close(one.id(), Close::Kill).await.unwrap();
    let three = sessions.create(shell(), limits).await.unwrap();
    sessions.close_all(Close::Kill).await;
    assert!(sessions.list().is_empty());
    assert!(matches!(two.state(), SessionState::Ended { .. }));
    assert!(matches!(three.state(), SessionState::Ended { .. }));
}

/// With no widget attached, a program that asks where the cursor is gets the session's
/// answer: `dd` waits for the six bytes of `ESC [2;1R` and `od` shows them. Unix only: on
/// Windows the query goes to the console host first, which may answer it itself.
#[cfg(unix)]
#[tokio::test]
async fn a_program_asking_for_the_cursor_gets_an_answer_with_no_widget_attached() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    wait_log(&session, 0, "$").await;
    // `\33`, not `\033`: dash's printf reads `\0` as a NUL.
    let ask = "stty -echo -icanon; printf '\\33[6n'; dd bs=1 count=6 2>/dev/null | od -An -c; \
               stty sane\r";
    session.write(ask.as_bytes()).await.unwrap();
    let log = wait_log(&session, 0, "R\n").await;
    assert!(
        log.contains("033   ["),
        "the answer reached the program: {log}"
    );
    sessions.close_all(Close::Kill).await;
}
