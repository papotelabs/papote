//! Programs on a pseudo-terminal ([`papote_process::pty`]), against `/bin/sh` on Unix: the
//! round trip, the exit status and the end of the output, the session and controlling
//! terminal, the resize, and the group kill (by `kill` and by drop).

#![cfg(unix)]
#![allow(
    unsafe_code,
    reason = "the group and session of a pid are read by libc calls; each block says why it holds"
)]

use crate::pty_common;

use papote_process::pty::{PtySize, spawn};
use papote_process::{Io, ProcessError, Spec};
use pty_common::{LIMIT, start, type_line};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const SIZE: PtySize = PtySize { cols: 80, rows: 25 };

/// An interactive shell, with a prompt the tests can tell from its output.
fn sh() -> Spec {
    Spec::new("/bin/sh").args(["-i"]).env("PS1", "$ ")
}

fn sh_c(script: &str) -> Spec {
    Spec::new("/bin/sh").args(["-c", script])
}

/// Whether the group `pgid` has a process still running, polled until none has or 10 s pass.
fn group_ends(pgid: u32) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    let pgid = libc::pid_t::try_from(pgid).unwrap();
    loop {
        if !group_runs(pgid) {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// On Linux, whether a process of the group is not a zombie: a killed grandchild is a zombie
/// until init reaps it, and the init of a container may never do (`docker run` without
/// `--init`), while the signal test below counts zombies as members.
#[cfg(target_os = "linux")]
fn group_runs(pgid: libc::pid_t) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return signal_reaches(pgid);
    };
    entries.flatten().any(|entry| {
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            return false;
        };
        // After the command's `(name)`: state, ppid, pgrp.
        let Some((_, rest)) = stat.rsplit_once(')') else {
            return false;
        };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        fields.len() > 2 && fields[0] != "Z" && fields[2].parse() == Ok(pgid)
    })
}

#[cfg(not(target_os = "linux"))]
fn group_runs(pgid: libc::pid_t) -> bool {
    signal_reaches(pgid)
}

/// Whether the group has any member, zombies included.
fn signal_reaches(pgid: libc::pid_t) -> bool {
    // SAFETY: signal 0 checks for existence only; nothing is sent.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

#[tokio::test]
async fn typed_input_reaches_the_program_its_status_comes_back_and_the_output_ends() {
    let folder = tempfile::tempdir().unwrap();
    let spec = sh()
        .env("PAPOTE_PTY_MARK", "round-trip-ok")
        .cwd(folder.path());
    let (mut pty, screen, mut input, reading) = start(&spec, SIZE);
    type_line(&mut input, "echo $PAPOTE_PTY_MARK; pwd").await;
    let after = screen.wait_for(0, "round-trip-ok").await;
    let folder_name = folder.path().file_name().unwrap().to_string_lossy();
    screen.wait_for(after, &folder_name).await;

    type_line(&mut input, "exit 7").await;
    let status = tokio::time::timeout(LIMIT, pty.wait()).await.unwrap();
    assert_eq!(status.unwrap().code(), Some(7));
    assert_eq!(pty.try_wait().unwrap().unwrap().code(), Some(7));
    assert!(pty.id().is_none(), "no id once it has exited");
    tokio::time::timeout(LIMIT, reading)
        .await
        .expect("the output ends (EIO read as the end) once the program has exited")
        .unwrap();
}

#[tokio::test]
async fn the_program_leads_its_session_and_group_with_the_terminal_as_its_own() {
    let script = "test -t 0 && : </dev/tty && echo ctty-ok; sleep 30";
    let (pty, screen, _input, _reading) = start(&sh_c(script), SIZE);
    screen.wait_for(0, "ctty-ok").await;
    let pid = libc::pid_t::try_from(pty.id().unwrap()).unwrap();
    // SAFETY: plain queries by pid.
    let (sid, pgid) = unsafe { (libc::getsid(pid), libc::getpgid(pid)) };
    assert_eq!(sid, pid, "the program leads a session of its own");
    assert_eq!(pgid, pid, "and the process group of that session");
}

#[tokio::test]
async fn a_resize_reaches_the_program() {
    let (pty, screen, mut input, _reading) = start(&sh(), SIZE);
    type_line(&mut input, "echo first; stty size").await;
    let after = screen.wait_for(0, "first\r\n").await;
    screen.wait_for(after, "25 80").await;

    pty.resize(PtySize {
        cols: 132,
        rows: 40,
    })
    .unwrap();
    type_line(&mut input, "echo resized; stty size").await;
    let after = screen.wait_for(after, "resized\r\n").await;
    screen.wait_for(after, "40 132").await;
}

#[tokio::test]
async fn kill_ends_the_group_and_the_output() {
    // Two levels under the program, in its group: a non-interactive shell has no job control.
    let script = "sh -c 'sleep 120 & sleep 120' & echo started; wait";
    let (mut pty, screen, _input, reading) = start(&sh_c(script), SIZE);
    screen.wait_for(0, "started").await;
    let pgid = pty.id().unwrap();
    tokio::time::timeout(LIMIT, pty.kill())
        .await
        .unwrap()
        .unwrap();
    assert!(pty.try_wait().unwrap().is_some(), "the program has ended");
    assert!(group_ends(pgid), "every process of the group is killed");
    tokio::time::timeout(LIMIT, reading)
        .await
        .expect("the output ends once the group is killed")
        .unwrap();
    assert!(pty.resize(PtySize { cols: 90, rows: 25 }).is_err());
    pty.kill()
        .await
        .expect("a second kill finds an empty group");
}

/// Ctrl C (byte 0x03) sends `SIGINT` to the foreground job, even when this process ignores it.
///
/// Each wait is for text only the program prints: the terminal echoes typed text as it comes,
/// before the shell has started or read the line (CI once saw `sleep 60` echoed, then the
/// shell's first prompt, then the echo of Enter), so a wait for the echo proves nothing. The
/// empty quotes keep each awaited text out of the echo of its line.
#[tokio::test]
async fn ctrl_c_interrupts_the_command_in_front_and_the_shell_stays() {
    // As a server started by `nohup` or as a script's background job is: an ignored signal
    // stays ignored across `exec`, which the terminal's program must not inherit.
    // SAFETY: setting a disposition, no handler; this test process never needs SIGINT.
    unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN) };
    let (mut pty, screen, mut input, _reading) = start(&sh(), SIZE);
    type_line(&mut input, r#"echo rea""dy"#).await;
    let after = screen.wait_for(0, "ready\r\n").await;
    // The command prints once it runs: a shell with job control gives the terminal to the
    // command's group in the child, before `exec`, so it is in front by then, and `exec` makes
    // it `sleep` in the same process.
    type_line(&mut input, r#"sh -c 'echo in-""front; exec sleep 60'"#).await;
    let after = screen.wait_for(after, "in-front\r\n").await;
    input.write_all(b"\x03").await.unwrap();
    input.flush().await.unwrap();
    type_line(&mut input, "echo status-$?").await;
    // 128 + 2: only `SIGINT` ends the command so; on its own it would end after 60 s, past the
    // wait's limit, with 0. The shell reads the line once the command has ended.
    screen.wait_for(after, "status-130").await;
    assert!(pty.try_wait().unwrap().is_none(), "the shell stays");
}

#[tokio::test]
async fn a_hangup_ends_an_interactive_shell() {
    let (mut pty, screen, mut input, reading) = start(&sh(), SIZE);
    type_line(&mut input, "echo ready").await;
    screen.wait_for(0, "ready\r\n").await;
    pty.hangup().unwrap();
    let status = tokio::time::timeout(LIMIT, pty.wait())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status.code(), None, "ended by the signal: {status:?}");
    tokio::time::timeout(LIMIT, reading)
        .await
        .expect("the output ends once the shell has left")
        .unwrap();
    pty.hangup().expect("a hangup after the end does nothing");
}

#[tokio::test]
async fn dropping_the_terminal_kills_the_group_even_after_the_program_exited() {
    // The program exits at once; what it started in the background stays in its group and
    // ignores the hangup of the terminal, so only the group kill on drop ends it.
    let script = "trap '' HUP; sleep 120 & echo started";
    let (mut pty, screen, _input, _reading) = start(&sh_c(script), SIZE);
    screen.wait_for(0, "started").await;
    let pgid = pty.id().unwrap();
    tokio::time::timeout(LIMIT, pty.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(
        group_runs(libc::pid_t::try_from(pgid).unwrap()),
        "the background sleep outlives the program"
    );
    drop(pty);
    assert!(group_ends(pgid), "dropping the terminal kills the group");
}

#[tokio::test]
async fn a_spec_with_streams_or_a_size_out_of_range_is_refused() {
    let piped = sh().stdout(Io::Piped);
    assert!(matches!(
        spawn(&piped, SIZE),
        Err(ProcessError::Spawn { source, .. }) if source.kind() == std::io::ErrorKind::InvalidInput
    ));
    for bad in [
        PtySize { cols: 0, rows: 25 },
        PtySize {
            cols: 80,
            rows: 40_000,
        },
    ] {
        assert!(matches!(
            spawn(&sh(), bad),
            Err(ProcessError::Spawn { source, .. }) if source.kind() == std::io::ErrorKind::InvalidInput
        ));
    }
}
