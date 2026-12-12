//! Extra pipes beyond the standard streams ([`Spec::pipe`]), against the platform shell: on
//! Windows `cmd`, whose `<&3` and `>&4` read the C runtime's inherited descriptors, the way
//! Chromium's `--remote-debugging-pipe` does.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use papote_process::{Flow, Io, Spec, spawn};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A shell running `script`.
fn shell(script: &str) -> Spec {
    if cfg!(windows) {
        // `/V:ON`: `!name!` is read when the command runs, after `set /p` wrote it.
        Spec::new("cmd").args(["/D", "/V:ON", "/C", script])
    } else {
        Spec::new("sh").args(["-c", script])
    }
}

#[tokio::test]
async fn the_child_reads_descriptor_3_and_writes_descriptor_4() {
    let script = if cfg!(windows) {
        "set /p line=<&3 & echo got !line!>&4 & echo out"
    } else {
        "read line <&3; echo \"got $line\" >&4; echo out"
    };
    let spec = shell(script)
        .pipe(3, Flow::ToChild)
        .pipe(4, Flow::FromChild)
        .stdout(Io::Piped);
    let mut child = spawn(&spec).unwrap();
    let mut to_child = child.take_pipe(3).expect("our end of 3");
    let mut from_child = child.take_pipe(4).expect("our end of 4");
    assert!(child.take_pipe(3).is_none(), "taken once");
    to_child.write_all(b"hello\r\n").await.unwrap();
    to_child.flush().await.unwrap();
    drop(to_child);
    let mut said = String::new();
    tokio::time::timeout(
        Duration::from_secs(20),
        from_child.read_to_string(&mut said),
    )
    .await
    .expect("the child answers and closes its end")
    .unwrap();
    assert_eq!(said.trim(), "got hello");
    let mut stdout = String::new();
    child
        .take_stdout()
        .unwrap()
        .read_to_string(&mut stdout)
        .await
        .unwrap();
    assert_eq!(stdout.trim(), "out", "standard output is its own pipe");
    assert!(child.wait().await.unwrap().success());
}

#[tokio::test]
async fn bad_descriptors_are_refused() {
    for spec in [
        shell("exit 0").pipe(2, Flow::ToChild),
        shell("exit 0").pipe(256, Flow::ToChild),
        shell("exit 0")
            .pipe(3, Flow::ToChild)
            .pipe(3, Flow::FromChild),
    ] {
        let error = spawn(&spec).expect_err("refused");
        assert!(error.to_string().contains("descriptor"), "{error}");
    }
}

#[tokio::test]
async fn killing_a_child_with_pipes_ends_its_tree() {
    let sleep = if cfg!(windows) {
        "ping -n 30 127.0.0.1 > NUL"
    } else {
        "sleep 30"
    };
    let mut child = spawn(&shell(sleep).pipe(3, Flow::FromChild)).unwrap();
    let mut from_child = child.take_pipe(3).unwrap();
    assert!(child.id().is_some());
    assert!(child.try_wait().unwrap().is_none(), "still running");
    child.kill().await.unwrap();
    assert!(child.try_wait().unwrap().is_some(), "gone after a kill");
    // Every holder of the child's end is dead, the pinging grandchild included: end of file.
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), from_child.read_to_end(&mut rest))
        .await
        .expect("end of file once the tree is gone")
        .unwrap();
}

/// A batch file run by `CreateProcessW` goes through `cmd.exe`, which reads `&` in an argument
/// as a second command (CVE-2024-24576): the two paths that build their own command line (extra
/// pipes, and the terminal) refuse one, and nothing of it runs.
#[cfg(windows)]
#[tokio::test]
async fn a_batch_file_is_refused_where_the_command_line_is_built_here() {
    let dir = tempfile::tempdir().unwrap();
    let ran = dir.path().join("ran.txt");
    let script = dir.path().join("run.CMD");
    std::fs::write(&script, format!("@echo %* > \"{}\"\r\n", ran.display())).unwrap();
    let with_pipe = Spec::new(&script)
        .arg("x & echo injected")
        .pipe(3, Flow::ToChild);
    let error = spawn(&with_pipe).expect_err("refused");
    assert!(error.to_string().contains("batch file"), "{error}");
    let size = papote_process::pty::PtySize { cols: 80, rows: 25 };
    let on_terminal = Spec::new(&script).arg("x & echo injected");
    let error = papote_process::pty::spawn(&on_terminal, size).expect_err("refused");
    assert!(error.to_string().contains("batch file"), "{error}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!ran.exists(), "the batch file never ran");
}
