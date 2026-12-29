//! The busy check on real shells: a program seen in front, and on Windows a shell's own
//! command, which no process shows.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::tests_real::{LIMIT, create, sessions, shell, wait_log};
use super::*;
use std::time::Duration;

/// Polls the busy check until `done` holds of it, or [`LIMIT`] passes; gives the last answer.
async fn busy_until(session: &Session, done: impl Fn(&Busy) -> bool) -> Busy {
    let started = std::time::Instant::now();
    loop {
        let busy = session.busy().await;
        if done(&busy) || started.elapsed() > LIMIT {
            return busy;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn runs(busy: &Busy, name: &str) -> bool {
    let Busy::Running(found) = busy else {
        return false;
    };
    found.iter().any(|p| {
        p.name
            .as_deref()
            .is_some_and(|n| n.to_ascii_lowercase().starts_with(name))
    })
}

fn idle(busy: &Busy) -> bool {
    *busy == Busy::Idle
}

#[tokio::test]
async fn a_shell_is_busy_while_a_program_runs_in_front_and_idle_at_its_prompt() {
    let sessions = sessions();
    let session = create(&sessions, shell()).await;
    wait_log(&session, 0, if cfg!(windows) { ">" } else { "$" }).await;
    let at_prompt = busy_until(&session, idle).await;
    assert_eq!(
        at_prompt,
        Busy::Idle,
        "at its prompt: {:?}",
        session.screen()
    );
    let (line, name): (&[u8], _) = if cfg!(windows) {
        (b"ping -n 3 127.0.0.1\r", "ping")
    } else {
        (b"sleep 2\r", "sleep")
    };
    session.write(line).await.unwrap();
    let found = busy_until(&session, |b| runs(b, name)).await;
    assert!(runs(&found, name), "{found:?}");
    let back = busy_until(&session, idle).await;
    assert_eq!(
        back,
        Busy::Idle,
        "back at its prompt: {:?}",
        session.screen()
    );
    sessions.close_all(Close::Kill).await;
    assert_eq!(session.busy().await, Busy::Idle, "an ended session");
}

/// PowerShell runs `Start-Sleep` itself: no process of the job shows it, the screen does.
#[cfg(windows)]
#[tokio::test]
async fn powershell_running_a_cmdlet_is_not_idle_then_idle_back_at_its_prompt() {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let powershell = format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe");
    let argv = vec![powershell, "-NoLogo".into(), "-NoProfile".into()];
    let sessions = sessions();
    let session = create(&sessions, super::tests::new_session(argv)).await;
    let at_prompt = busy_until(&session, idle).await;
    assert_eq!(
        at_prompt,
        Busy::Idle,
        "at its prompt: {:?}",
        session.screen()
    );

    session.write(b"Start-Sleep 4\r").await.unwrap();
    let sleeping = busy_until(&session, |b| !idle(b)).await;
    assert_eq!(
        sleeping,
        Busy::Unknown,
        "no process, no prompt: {:?}",
        session.screen()
    );
    let back = busy_until(&session, idle).await;
    assert_eq!(
        back,
        Busy::Idle,
        "back at its prompt: {:?}",
        session.screen()
    );
    sessions.close_all(Close::Kill).await;
}
