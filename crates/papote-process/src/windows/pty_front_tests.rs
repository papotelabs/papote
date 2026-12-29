//! What runs in front of a terminal's program on Windows: the rule on a made-up process table,
//! then real shells on ConPTY, idle and running a program.

// A broken setup panics: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{Entry, in_front};
use crate::Spec;
use crate::pty::{ForegroundProcess, Pty, PtySize, spawn};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const SIZE: PtySize = PtySize { cols: 80, rows: 25 };

fn entry(pid: u32, parent: u32, name: &str) -> Entry {
    Entry {
        pid,
        parent,
        name: name.into(),
    }
}

fn front(pid: u32, name: &str) -> ForegroundProcess {
    ForegroundProcess {
        pid,
        name: Some(name.into()),
    }
}

#[test]
fn the_program_alone_is_not_in_front_and_its_children_are() {
    let system = [
        entry(1, 0, "papote-server.exe"),
        entry(10, 1, "cmd.exe"),
        entry(11, 10, "PING.EXE"),
        entry(12, 10, "node.exe"),
        entry(99, 1, "conhost.exe"),
    ];
    assert_eq!(in_front(10, &[10], &system), []);
    assert_eq!(
        in_front(10, &[10, 11, 12], &system),
        [front(11, "PING.EXE"), front(12, "node.exe")]
    );
}

#[test]
fn a_launchers_real_shell_is_the_program_one_level_only() {
    let system = [
        entry(10, 1, "bash.exe"),
        entry(11, 10, "bash.exe"),
        entry(12, 11, "bash.exe"),
        entry(13, 12, "sleep.exe"),
    ];
    assert_eq!(
        in_front(10, &[10, 11], &system),
        [],
        "Git Bash at its prompt"
    );
    assert_eq!(
        in_front(10, &[10, 11, 12, 13], &system),
        [front(12, "bash.exe"), front(13, "sleep.exe")],
        "a bash typed at the prompt is a program in front"
    );
}

#[test]
fn a_launcher_with_another_child_name_is_not_folded() {
    let system = [entry(10, 1, "pwsh.exe"), entry(11, 10, "node.exe")];
    assert_eq!(in_front(10, &[10, 11], &system), [front(11, "node.exe")]);
}

#[test]
fn console_hosts_and_wsl_helpers_are_not_programs() {
    let system = [
        entry(10, 1, "wsl.exe"),
        entry(11, 10, "wslhost.exe"),
        entry(12, 11, "conhost.exe"),
        entry(13, 10, "OpenConsole.exe"),
    ];
    assert_eq!(in_front(10, &[10, 11, 12, 13], &system), []);
}

#[test]
fn a_member_gone_from_the_snapshot_is_left_out() {
    let system = [entry(10, 1, "cmd.exe")];
    assert_eq!(in_front(10, &[10, 11], &system), []);
}

/// Starts `spec` on a terminal whose output is drained; the input is given back, with the lock
/// that keeps it from the test counting console hosts.
async fn start(
    spec: &Spec,
) -> (
    Pty,
    crate::pty::PtyWriter,
    tokio::sync::MutexGuard<'static, ()>,
) {
    let counting = super::super::CONSOLE_HOSTS_COUNTED.lock().await;
    let mut pty = spawn(spec, SIZE).unwrap();
    let mut output = pty.take_reader().unwrap();
    tokio::spawn(async move { tokio::io::copy(&mut output, &mut tokio::io::sink()).await });
    let input = pty.take_writer().unwrap();
    (pty, input, counting)
}

/// What is in front of `pty`, asked as the Terminal plugin asks: off the runtime's workers.
async fn foreground(pty: &Pty) -> Vec<ForegroundProcess> {
    let probe = pty.probe();
    tokio::task::spawn_blocking(move || probe.foreground())
        .await
        .unwrap()
        .unwrap()
}

/// Polls until `done` holds of what is in front, for up to 30 s (a slow runner's shell may take
/// several seconds to start); gives the last answer.
async fn front_until(
    pty: &Pty,
    done: impl Fn(&[ForegroundProcess]) -> bool,
) -> Vec<ForegroundProcess> {
    let start = Instant::now();
    loop {
        let found = foreground(pty).await;
        if done(&found) || start.elapsed() > Duration::from_secs(30) {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn named(found: &[ForegroundProcess], name: &str) -> bool {
    found.iter().any(|p| {
        p.name
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    })
}

#[tokio::test]
async fn cmd_is_busy_while_ping_runs_and_idle_before_and_after() {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let (pty, mut input, _counting) =
        start(&Spec::new(format!(r"{root}\System32\cmd.exe")).args(["/D"])).await;
    // Idle for a while: nothing of its own runs behind the prompt.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(foreground(&pty).await, [], "cmd at its prompt");
    input.write_all(b"ping -n 4 127.0.0.1\r").await.unwrap();
    input.flush().await.unwrap();
    let busy = front_until(&pty, |f| named(f, "ping.exe")).await;
    assert!(named(&busy, "ping.exe"), "{busy:?}");
    let idle = front_until(&pty, <[_]>::is_empty).await;
    assert_eq!(idle, [], "ping has ended");
}

#[tokio::test]
async fn nothing_is_in_front_once_the_terminal_is_dropped() {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let (pty, _input, _counting) =
        start(&Spec::new(format!(r"{root}\System32\cmd.exe")).args(["/D"])).await;
    let probe = pty.probe();
    drop(pty);
    assert_eq!(probe.foreground().unwrap(), []);
}

/// A shell installed on this machine, running a few seconds of work, then idle at its prompt:
/// what it leaves in its job. Skipped (passes) where the shell is not installed.
///
/// A shell's start-up runs programs of its own (Git Bash's login profile and prompt fork
/// `bash.exe` subshells and run `git.exe`), in front while they run, for as long as the machine
/// takes. So the work is typed at once (the console keeps it until the shell reads it), and the
/// prompt is checked once the work has run and ended: the shell is surely up and done starting.
async fn idle_and_busy(program: &str, args: &[&str], run: &[u8], busy_name: &str) {
    if !std::path::Path::new(program).exists() {
        eprintln!("{program} is not installed: skipped");
        return;
    }
    let (pty, mut input, _counting) = start(&Spec::new(program).args(args)).await;
    input.write_all(run).await.unwrap();
    input.flush().await.unwrap();
    let busy = front_until(&pty, |f| named(f, busy_name)).await;
    assert!(named(&busy, busy_name), "{program}: {busy:?}");
    let idle = front_until(&pty, <[_]>::is_empty).await;
    assert_eq!(
        idle,
        [],
        "{program} at its prompt once {busy_name} has ended"
    );
}

#[tokio::test]
async fn git_bash_at_its_prompt_is_idle_and_busy_while_sleep_runs() {
    idle_and_busy(
        r"C:\Program Files\Git\bin\bash.exe",
        &["--login", "-i"],
        b"sleep 4\r",
        "sleep.exe",
    )
    .await;
}

#[tokio::test]
async fn powershell_at_its_prompt_is_idle_and_busy_while_ping_runs() {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    idle_and_busy(
        &format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"),
        &["-NoLogo", "-NoProfile"],
        b"ping -n 5 127.0.0.1\r",
        "ping.exe",
    )
    .await;
}

#[tokio::test]
async fn wsl_shows_nothing_in_front_its_helpers_are_not_programs() {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let wsl = format!(r"{root}\System32\wsl.exe");
    if !std::path::Path::new(&wsl).exists() {
        eprintln!("WSL is not installed: skipped");
        return;
    }
    // GitHub's Windows runners have wsl.exe but no distribution: it exits at once, closing the pipe.
    let has_distribution = tokio::process::Command::new(&wsl)
        .args(["--list", "--quiet"])
        .output()
        .await
        .is_ok_and(|out| {
            out.status.success() && out.stdout.iter().any(|b| b.is_ascii_alphanumeric())
        });
    if !has_distribution {
        eprintln!("WSL has no distribution: skipped");
        return;
    }
    let (pty, mut input, _counting) = start(&Spec::new(&wsl)).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        foreground(&pty).await,
        [],
        "wslhost.exe and conhost.exe are WSL's own"
    );
    input.write_all(b"sleep 20\r").await.unwrap();
    input.flush().await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    // The Linux side is not made of Windows processes: a running `sleep` is not seen.
    assert_eq!(foreground(&pty).await, []);
}
