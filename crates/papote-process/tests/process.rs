//! Against real programs: the platform shell (`cmd` on Windows, `sh` elsewhere).

use papote_process::{Io, Limits, Spec, run, spawn};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// A shell running `script`.
fn shell(script: &str) -> Spec {
    if cfg!(windows) {
        Spec::new("cmd").args(["/D", "/C", script])
    } else {
        Spec::new("sh").args(["-c", script])
    }
}

fn limits(secs: u64, max_output: usize) -> Limits {
    Limits {
        timeout: Duration::from_secs(secs),
        max_output,
    }
}

#[tokio::test]
async fn runs_to_completion_with_status_and_output() {
    let done = run(&shell("echo hello"), limits(20, 1024)).await.unwrap();
    assert!(done.status.unwrap().success());
    assert_eq!(String::from_utf8_lossy(&done.stdout).trim(), "hello");
    assert_eq!(done.dropped, (0, 0));
    assert!(!done.cut, "the output ended with the child");

    let failed = run(&shell("exit 3"), limits(20, 1024)).await.unwrap();
    assert_eq!(failed.status.unwrap().code(), Some(3));
}

#[tokio::test]
async fn caps_output_and_says_how_much_was_dropped() {
    let dir = std::env::temp_dir().join(format!("papote-process-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("big.txt");
    std::fs::write(&file, vec![b'x'; 100_000]).unwrap();
    let print = if cfg!(windows) { "type" } else { "cat" };
    let done = run(
        &shell(&format!("{print} {}", file.display())),
        limits(20, 1000),
    )
    .await
    .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(done.status.unwrap().success());
    assert_eq!(done.stdout.len(), 1000);
    assert_eq!(done.dropped.0, 99_000);
}

#[tokio::test]
async fn kills_the_tree_on_timeout() {
    let sleep = if cfg!(windows) {
        "ping -n 30 127.0.0.1 > NUL"
    } else {
        "sleep 30"
    };
    let start = Instant::now();
    let done = run(
        &Spec::new(if cfg!(windows) { "cmd" } else { "sh" }).args(if cfg!(windows) {
            vec!["/D", "/C", sleep]
        } else {
            vec!["-c", sleep]
        }),
        Limits {
            timeout: Duration::from_millis(500),
            max_output: 1024,
        },
    )
    .await
    .unwrap();
    assert!(done.timed_out());
    // `ping` is a grandchild holding the pipes: the run ends only if the tree was killed.
    assert!(
        start.elapsed() < Duration::from_secs(15),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn pipes_stdin_and_stdout_of_a_supervised_child() {
    // `sort` and `cat` echo stdin once it closes.
    let script = if cfg!(windows) { "sort" } else { "cat" };
    let mut child = spawn(&shell(script).stdin(Io::Piped).stdout(Io::Piped)).unwrap();
    let mut stdin = child.take_stdin().unwrap();
    stdin.write_all(b"abc\n").await.unwrap();
    stdin.flush().await.unwrap();
    drop(stdin);
    let mut out = BufReader::new(child.take_stdout().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).await.unwrap();
    assert_eq!(line.trim(), "abc");
    assert!(child.wait().await.unwrap().success());
}

#[tokio::test]
async fn kill_stops_a_running_child() {
    let mut child = spawn(&shell(if cfg!(windows) {
        "ping -n 30 127.0.0.1 > NUL"
    } else {
        "sleep 30"
    }))
    .unwrap();
    assert!(child.try_wait().unwrap().is_none());
    child.kill().await.unwrap();
    assert!(child.try_wait().unwrap().is_some());
}

#[tokio::test]
async fn a_missing_program_is_a_spawn_error() {
    let err = spawn(&Spec::new("papote-no-such-program-xyz")).unwrap_err();
    assert!(
        err.to_string().contains("papote-no-such-program-xyz"),
        "{err}"
    );
}

#[tokio::test]
async fn env_clear_passes_only_the_variables_set() {
    // The shell by its full path: with no PATH, nothing is looked up.
    let spec = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        Spec::new(format!(r"{root}\System32\cmd.exe")).args([
            "/D",
            "/C",
            "echo [%USERNAME%][%ONLY%][%SystemDrive%][%windir%]",
        ])
    } else {
        Spec::new("/bin/sh").args(["-c", "echo \"[$HOME][$ONLY]\""])
    };
    let done = run(&spec.env_clear().env("ONLY", "1"), limits(20, 1024))
        .await
        .unwrap();
    let out = String::from_utf8_lossy(&done.stdout).trim().to_owned();
    if cfg!(windows) {
        // An unset variable is echoed as written. The OS's own are kept: without
        // `SystemDrive` a program like PowerShell makes a `%SystemDrive%` folder where it runs.
        let root = std::env::var("SystemRoot").unwrap();
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| root[..2].to_owned());
        let windir = std::env::var("windir").unwrap_or(root);
        assert_eq!(out, format!("[%USERNAME%][1][{drive}][{windir}]"));
    } else {
        assert_eq!(out, "[][1]");
    }
}

#[tokio::test]
async fn input_reaches_stdin_and_ends_it() {
    let spec = if cfg!(windows) {
        // `findstr` echoes the lines it reads that match anything.
        Spec::new("findstr").arg("^")
    } else {
        Spec::new("cat")
    };
    let done =
        papote_process::run_with_input(&spec, Some(b"from stdin\n".to_vec()), limits(20, 1024))
            .await
            .unwrap();
    assert!(done.status.unwrap().success());
    assert_eq!(String::from_utf8_lossy(&done.stdout).trim(), "from stdin");
}

/// `stop` ends a child that ignores nothing within its grace (Unix: `sh` ends on `SIGTERM`),
/// and kills one at once on Windows; either way it returns once the child is gone.
#[tokio::test]
async fn stop_ends_the_child_within_its_grace() {
    let sleep = if cfg!(windows) {
        "ping -n 30 127.0.0.1 > NUL"
    } else {
        "sleep 30"
    };
    let mut child = spawn(&shell(sleep)).unwrap();
    let start = Instant::now();
    child.stop(Duration::from_secs(5)).await.unwrap();
    assert!(child.try_wait().unwrap().is_some());
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

/// On Unix, a child that ignores `SIGTERM` is killed once the grace is over.
#[cfg(unix)]
#[tokio::test]
async fn stop_kills_a_child_that_ignores_the_signal() {
    let mut child = spawn(&shell("trap '' TERM; sleep 30")).unwrap();
    // Let the shell install its trap.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let start = Instant::now();
    child.stop(Duration::from_millis(300)).await.unwrap();
    assert!(child.try_wait().unwrap().is_some());
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

/// On Unix, a grandchild that starts a session of its own (`setsid`) escapes the group kill
/// and holds stdout open: the run still returns soon after the child's exit, with what was
/// read, marked cut.
#[cfg(unix)]
#[tokio::test]
async fn a_grandchild_holding_stdout_cannot_keep_the_run_open() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    // The shell waits for the pid file, written once `setsid` has left the group: ending
    // sooner, it would have its group killed with `setsid` still in it on a slow machine.
    let script = format!(
        "command -v setsid >/dev/null || exit 77; \
         setsid sh -c 'echo $$ > \"{0}.tmp\"; mv \"{0}.tmp\" \"{0}\"; exec sleep 1000' & \
         while [ ! -e \"{0}\" ]; do sleep 0.01; done; echo hi",
        pid_file.display()
    );
    let start = Instant::now();
    let done = tokio::time::timeout(
        Duration::from_secs(20),
        run(&shell(&script), limits(30, 1024)),
    )
    .await
    .expect("the run returns though the grandchild holds stdout")
    .unwrap();
    if done.status.and_then(|s| s.code()) == Some(77) {
        eprintln!("no setsid here: skipped");
        return;
    }
    let elapsed = start.elapsed();
    // The grandchild is outside every tree this crate kills: end it here.
    if let Ok(pid) = std::fs::read_to_string(&pid_file) {
        let _ = run(&Spec::new("kill").args(["-9", pid.trim()]), limits(5, 0)).await;
    }
    assert!(done.status.unwrap().success());
    assert_eq!(done.stdout, b"hi\n");
    assert!(done.cut, "the output never ended: it is marked cut");
    assert!(
        elapsed < papote_process::OUTPUT_GRACE + Duration::from_secs(5),
        "{elapsed:?}"
    );
}

/// Dropping a supervised child ends its whole tree, not its first process only: a shell's
/// program would otherwise live on, holding the pipe, and its output never end. (On Windows
/// the Job object does it.)
#[cfg(unix)]
#[tokio::test]
async fn dropping_the_child_ends_its_whole_tree() {
    let mut child = spawn(&shell("sleep 60 & echo started; wait").stdout(Io::Piped)).unwrap();
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).await.unwrap();
    assert_eq!(line.trim(), "started");
    drop(child);
    let mut rest = Vec::new();
    let ended = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::io::AsyncReadExt::read_to_end(&mut stdout, &mut rest),
    )
    .await;
    assert!(ended.is_ok(), "a process of the tree still holds stdout");
}

/// Whether process `pid` is gone (or only a zombie waiting for its parent to reap it).
#[cfg(unix)]
async fn is_gone(pid: &str) -> bool {
    let done = run(
        &Spec::new("ps").args(["-o", "stat=", "-p", pid]),
        limits(10, 1024),
    )
    .await
    .unwrap();
    let state = String::from_utf8_lossy(&done.stdout);
    state.trim().is_empty() || state.trim_start().starts_with('Z')
    // `ps` of a pid that is gone prints nothing and fails: not an error here.
}

/// A shell that starts a sleeper and exits leaves its group running; dropping the child
/// (the run's end) still kills the group, though its first process has gone.
#[cfg(unix)]
#[tokio::test]
async fn dropping_the_child_kills_a_group_whose_first_process_exited() {
    let mut child = spawn(&shell("sleep 60 & echo $!").stdout(Io::Piped)).unwrap();
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).await.unwrap();
    let pid = line.trim().to_string();
    assert!(!pid.is_empty(), "the shell printed the sleeper's pid");
    // The shell exits on its own (a zombie until reaped: still not running).
    let shell_pid = child.id().unwrap().to_string();
    let exited = tokio::time::timeout(Duration::from_secs(20), async {
        while !is_gone(&shell_pid).await {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert!(exited.is_ok(), "the shell exits");
    assert!(!is_gone(&pid).await, "the sleeper runs after the shell");
    drop(child);
    let gone = tokio::time::timeout(Duration::from_secs(20), async {
        while !is_gone(&pid).await {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert!(gone.is_ok(), "the sleeper outlived the dropped child");
}
