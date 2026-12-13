//! The second half of a session on real shells: the busy check, the wait after a write, the
//! holder and its viewers, the take-over and the share, the screen of a full-screen program.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::tests_real::{LIMIT, create, sessions, shell, wait_log};
use super::*;
use std::time::Duration;

fn conversation(n: u8) -> ConversationId {
    ConversationId::parse(&format!("c_000000000000000000000000{n:02}")).unwrap()
}

fn agent(n: u8) -> Caller {
    Caller::Agent {
        conversation: conversation(n),
    }
}

/// A shell opened by conversation 1's agent.
fn agents_shell() -> NewSession {
    let mut new = shell();
    new.owner = Owner::Agent {
        conversation: conversation(1),
    };
    new
}

/// Polls the busy check until `done` holds of it; gives the last answer.
async fn busy_until(
    session: &Session,
    done: impl Fn(&[ForegroundProcess]) -> bool,
) -> Vec<ForegroundProcess> {
    let started = std::time::Instant::now();
    loop {
        let found = session.busy().await.unwrap();
        if done(&found) || started.elapsed() > LIMIT {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn runs(found: &[ForegroundProcess], name: &str) -> bool {
    found.iter().any(|p| {
        p.name
            .as_deref()
            .is_some_and(|n| n.to_ascii_lowercase().starts_with(name))
    })
}

#[tokio::test]
async fn a_shell_is_busy_while_a_program_runs_in_front_and_idle_at_its_prompt() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    wait_log(&session, 0, if cfg!(windows) { ">" } else { "$" }).await;
    assert_eq!(session.busy().await.unwrap(), [], "at its prompt");
    let (line, name): (&[u8], _) = if cfg!(windows) {
        (b"ping -n 3 127.0.0.1\r", "ping")
    } else {
        (b"sleep 2\r", "sleep")
    };
    session.write(line).await.unwrap();
    let found = busy_until(&session, |f| runs(f, name)).await;
    assert!(runs(&found, name), "{found:?}");
    let found = busy_until(&session, <[_]>::is_empty).await;
    assert_eq!(found, [], "back at its prompt");
    sessions.close_all(Close::Kill).await;
    assert_eq!(session.busy().await.unwrap(), [], "an ended session");
}

#[tokio::test]
async fn a_write_waits_for_its_pattern_then_for_quiet() {
    let sessions = sessions();
    let session = create(&sessions, agents_shell()).await;
    let owner = agent(1);
    // Typed once the prompt is up: typed sooner, the terminal echoes the line before the
    // shell prints its prompt, which then starts the output's line (`$ DONE`).
    wait_log(&session, 0, if cfg!(windows) { ">" } else { "$" }).await;
    // Typed with a quote or caret inside, so the echo of the line does not match.
    let line: &[u8] = if cfg!(windows) {
        b"echo DO^NE\r"
    } else {
        b"echo DO\"\"NE\r"
    };
    let until = Wait::new(Some(10_000), Some(r"(?m)^DONE$"), Some(20), 100).unwrap();
    let waited = session.write_and_wait(&owner, line, &until).await.unwrap();
    assert_eq!(waited.reason, WaitEnd::Matched);
    assert!(session.read_since(waited.from).text.contains("DONE\n"));

    let quiet = Wait::new(Some(300), None, Some(20), 100).unwrap();
    let waited = session.write_and_wait(&owner, b"\r", &quiet).await.unwrap();
    assert_eq!(waited.reason, WaitEnd::Quiet);

    let refused = session.write_and_wait(&agent(2), b"\r", &quiet).await;
    assert!(matches!(
        refused,
        Err(SessionError::Access(AccessError::NotShared))
    ));
    let exit = session
        .write_and_wait(&owner, b"exit 0\r", &until)
        .await
        .unwrap();
    assert_eq!(exit.reason, WaitEnd::Exit);
}

#[tokio::test]
async fn one_widget_holds_viewers_take_the_hold_and_a_holder_that_leaves_frees_it() {
    let sessions = sessions();
    let session = create(&sessions, agents_shell()).await;
    let mut events = session.subscribe();
    let first = session.seat();
    let second = session.seat();
    assert!(first.holds() && !second.holds());
    assert_eq!(session.seats(), 2);
    assert!(session.shared().lock().answerer == Answerer::Widget);
    assert!(matches!(
        second.input(b"x").await,
        Err(SessionError::Seat(SeatError::NotHolder))
    ));
    assert!(matches!(
        second.resize(TermSize::new(100, 30)).await,
        Err(SessionError::Seat(SeatError::NotHolder))
    ));

    second.hold();
    assert!(second.holds() && !first.holds(), "the first goes read-only");
    assert!(first.input(b"x").await.is_err());
    second.resize(TermSize::new(100, 30)).await.unwrap();
    assert_eq!(session.size(), TermSize::new(100, 30));
    second.input(b"\r").await.unwrap();
    assert_eq!(session.typing(), Some(Caller::Person));
    assert!(session.person_typed(&conversation(1)), "the agent is told");
    assert!(!session.person_typed(&conversation(1)));

    let second_id = second.id();
    drop(second);
    assert_eq!(session.holder(), None);
    assert!(
        session.shared().lock().answerer == Answerer::Session,
        "no widget answers the program now"
    );
    let holders: Vec<Option<SeatId>> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            SessionEvent::Holder(holder) => Some(holder),
            _ => None,
        })
        .collect();
    assert_eq!(holders, [Some(first.id()), Some(second_id), None]);
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn a_take_over_stops_the_agent_until_it_is_dropped_and_reading_still_works() {
    let sessions = sessions();
    let session = create(&sessions, agents_shell()).await;
    let owner = agent(1);
    session.write_as(&owner, b"\r").await.unwrap();
    assert_eq!(session.typing(), Some(owner.clone()));
    let take_over = session.take_over();
    assert!(session.held());
    assert!(matches!(
        session.write_as(&owner, b"\r").await,
        Err(SessionError::Access(AccessError::Held))
    ));
    assert!(matches!(
        session.resize_as(&owner, TermSize::new(90, 30)).await,
        Err(SessionError::Access(AccessError::Held))
    ));
    assert!(matches!(
        sessions.close_as(&owner, session.id(), Close::Kill).await,
        Err(SessionError::Access(AccessError::Held))
    ));
    assert_eq!(session.check(&owner, Op::Read), Ok(()));
    session.write_as(&Caller::Person, b"\r").await.unwrap();
    drop(take_over);
    assert!(!session.held());
    session.write_as(&owner, b"\r").await.unwrap();
    assert!(matches!(
        sessions
            .close_as(&agent(2), session.id(), Close::Kill)
            .await,
        Err(SessionError::Access(AccessError::NotShared))
    ));
    sessions
        .close_as(&owner, session.id(), Close::Kill)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_share_grants_other_conversations_and_resets_when_the_program_ends() {
    let sessions = sessions();
    let mut new = shell();
    new.share = Share::starting(&Owner::Person, Share::Read);
    let session = create(&sessions, new).await;
    let other = agent(2);
    assert_eq!(session.access(&other), Access::Read);
    assert!(matches!(
        session.write_as(&other, b"\r").await,
        Err(SessionError::Access(AccessError::ReadOnly))
    ));
    session.set_share(Share::ReadWrite).unwrap();
    session.write_as(&other, b"\r").await.unwrap();
    assert!(matches!(
        sessions.close_as(&other, session.id(), Close::Kill).await,
        Err(SessionError::Access(AccessError::NotOwner))
    ));
    session.write(b"exit 0\r").await.unwrap();
    tokio::time::timeout(LIMIT, session.ended()).await.unwrap();
    assert_eq!(session.share(), Share::None);
    assert!(matches!(
        session.set_share(Share::Read),
        Err(SessionError::Ended)
    ));
    sessions.close_all(Close::Kill).await;
}

/// A program that switches to the alternate screen and draws on it, then waits. The text is cut
/// in two in the command, so the echo of the command is not it.
const FULL_SCREEN: &[u8] = if cfg!(windows) {
    b"powershell -NoLogo -NoProfile -Command \"$e=[char]27; [Console]::Write($e+'[?1049h'+$e+'[2J'+$e+'[3;5HALT-'+'SCREEN'); Start-Sleep 30\"\r"
} else {
    b"printf '\\033[?1049h\\033[2J\\033[3;5HALT-''SCREEN'; sleep 30\r"
};

/// The screen is the emulator's, exact, with the cursor. Whether the alternate-screen flag is
/// seen depends on the platform: on Unix the program's own `?1049h` reaches the emulator; on
/// Windows it depends on ConPTY's version: Windows 11 23H2 (build 22631, *verified*) keeps the
/// alternate screen itself and sends a repaint of it, without `?1049h`, so the flag stays off
/// and the repaint reaches the line log; the console host of GitHub's Windows Server runners
/// passes `?1049h` through, as on Unix. Either way the flag, the session and the line log agree.
#[tokio::test]
async fn the_screen_of_a_full_screen_program_is_read_from_the_emulator() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    session.write(FULL_SCREEN).await.unwrap();
    let screen = tokio::time::timeout(LIMIT, async {
        loop {
            let screen = session.screen();
            if screen.rows.get(2).is_some_and(|r| r == "    ALT-SCREEN") {
                return screen;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("not drawn: {:?}", session.screen()));
    assert!(
        screen
            .rows
            .iter()
            .enumerate()
            .all(|(i, r)| i == 2 || r.is_empty()),
        "the cleared screen: {screen:?}"
    );
    assert_eq!((screen.cursor_row, screen.cursor_col), (2, 14));
    let alternate = screen.alternate_screen;
    assert!(
        alternate || cfg!(windows),
        "on Unix the switch reaches the emulator"
    );
    assert_eq!(session.alternate_screen(), alternate);
    assert_eq!(
        session.read_since(0).text.contains("ALT-SCREEN"),
        !alternate,
        "the line log leaves a full-screen program's output out when it sees the switch"
    );
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn a_viewer_seat_never_holds_on_joining_and_a_close_tells_the_widgets() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let viewer = session.viewer_seat();
    assert_eq!(session.holder(), None, "a viewer does not hold, even alone");
    assert_eq!(session.answerer(), Answerer::Session);
    viewer.hold();
    assert_eq!(session.holder(), Some(viewer.id()));
    assert_eq!(session.answerer(), Answerer::Widget);

    let mut events = session.subscribe();
    sessions.close(session.id(), Close::Kill).await.unwrap();
    let closed = tokio::time::timeout(LIMIT, async {
        loop {
            match events.recv().await {
                Ok(SessionEvent::Closed) => return true,
                Ok(_) => continue,
                Err(_) => return false,
            }
        }
    })
    .await;
    assert_eq!(closed, Ok(true), "the last event is Closed");
}

#[tokio::test]
async fn an_agents_write_queued_behind_another_is_refused_once_the_person_takes_over() {
    let sessions = sessions();
    let session = create(&sessions, agents_shell()).await;
    let owner = agent(1);
    // Another write has the input (the person's long paste).
    let input = session.shared().writer.lock().await;
    let write = session.write_as(&owner, b"echo late\r");
    tokio::pin!(write);
    // Polled once: it passes the rules as they are and waits for its turn at the input.
    tokio::select! {
        biased;
        done = &mut write => panic!("it waits for the input: {done:?}"),
        () = std::future::ready(()) => {}
    }
    let take_over = session.take_over();
    drop(input);
    assert!(matches!(
        write.await,
        Err(SessionError::Access(AccessError::Held))
    ));
    assert_ne!(
        session.typing(),
        Some(owner.clone()),
        "nothing was typed for it"
    );
    drop(take_over);
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn a_close_refused_for_a_take_over_leaves_the_session_registered() {
    let sessions = sessions();
    let session = create(&sessions, agents_shell()).await;
    let owner = agent(1);
    let take_over = session.take_over();
    assert!(matches!(
        sessions.close_as(&owner, session.id(), Close::Kill).await,
        Err(SessionError::Access(AccessError::Held))
    ));
    assert!(
        sessions.get(session.id()).is_ok(),
        "still there, still held"
    );
    assert_eq!(sessions.counts().running, 1);
    drop(take_over);
    sessions
        .close_as(&owner, session.id(), Close::Kill)
        .await
        .unwrap();
    assert!(sessions.get(session.id()).is_err());
}

#[tokio::test]
async fn a_holders_keys_queued_behind_another_write_stop_once_a_viewer_takes_the_hold() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    let (holder, viewer) = (session.seat(), session.seat());
    let input = session.shared().writer.lock().await;
    let keys = holder.input(b"echo late\r");
    tokio::pin!(keys);
    // Polled once: it holds now, and waits for its turn at the input.
    tokio::select! {
        biased;
        done = &mut keys => panic!("it waits for the input: {done:?}"),
        () = std::future::ready(()) => {}
    }
    viewer.hold();
    drop(input);
    assert!(matches!(
        keys.await,
        Err(SessionError::Seat(SeatError::NotHolder))
    ));
    assert_eq!(session.typing(), None, "nothing was typed for the person");
    sessions.close_all(Close::Kill).await;
}

#[tokio::test]
async fn an_agents_resize_queued_before_a_take_over_is_refused() {
    let sessions = sessions();
    let session = create(&sessions, agents_shell()).await;
    let before = session.size();
    let owner = agent(1);
    let resize = session.resize_as(&owner, TermSize::new(100, 40));
    tokio::pin!(resize);
    // Polled once: it passes the rules and is queued for the PTY's owner, which has not run.
    tokio::select! {
        biased;
        done = &mut resize => panic!("it waits for the PTY's owner: {done:?}"),
        () = std::future::ready(()) => {}
    }
    let take_over = session.take_over();
    assert!(matches!(
        resize.await,
        Err(SessionError::Access(AccessError::Held))
    ));
    assert_eq!(session.size(), before, "the emulator kept its size");
    drop(take_over);
    sessions.close_all(Close::Kill).await;
}
