// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

//! A spawned program as the plugin drives it: output read as it comes, input written, the
//! whole tree killed, and the run's folders removed and its place freed at the end.

use super::tests::{Lab, lab, request, shell};
use super::*;
use crate::child::{Child, Output};
use std::time::Instant;

/// The shell's arguments for `script`, written once per OS.
fn script(windows: &[&str], unix: &str) -> Vec<String> {
    if cfg!(windows) {
        let mut words = vec!["/D".to_owned(), "/C".to_owned()];
        words.extend(windows.iter().map(|w| (*w).to_owned()));
        words
    } else {
        vec!["-c".into(), unix.into()]
    }
}

async fn spawned(lab: &Lab, args: Vec<String>) -> Child {
    spawn(&lab.broker, request(&shell().0.name, args))
        .await
        .unwrap()
}

/// The run folders left in `${data}`.
fn runs_left(lab: &Lab) -> usize {
    std::fs::read_dir(lab.data.join(RUNS_FOLDER))
        .map(|d| d.count())
        .unwrap_or(0)
}

/// Reads `which` to its end.
async fn read_to_end(child: &mut Child, which: Output) -> Vec<u8> {
    let mut all = Vec::new();
    while let Some(bytes) = child.read(which, 65_536, Duration::from_secs(20)).await {
        all.extend(bytes);
    }
    all
}

#[tokio::test]
async fn output_is_read_as_it_comes() {
    let lab = lab();
    let args = script(
        &[
            "echo",
            "one",
            "&",
            "ping",
            "-n",
            "3",
            "127.0.0.1",
            ">nul",
            "&",
            "echo",
            "two",
        ],
        "echo one; sleep 2; echo two",
    );
    let mut child = spawned(&lab, args).await;
    let first = child
        .read(Output::Stdout, 1024, Duration::from_secs(20))
        .await
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&first).trim(), "one");
    assert_eq!(child.status(), None, "still running after its first line");
    // Nothing more yet: an empty read after a short wait, not the end.
    let none = child
        .read(Output::Stdout, 1024, Duration::from_millis(100))
        .await;
    assert_eq!(none, Some(Vec::new()));
    let rest = read_to_end(&mut child, Output::Stdout).await;
    assert_eq!(String::from_utf8_lossy(&rest).trim(), "two");
    let ended = child.wait().await;
    assert_eq!(ended.exit_code, Some(0));
    assert!(!ended.killed && !ended.timed_out);
    assert_eq!(
        runs_left(&lab),
        0,
        "its folders are removed when wait returns"
    );
}

#[tokio::test]
async fn input_is_written_and_closed() {
    let lab = lab();
    let args = script(
        &["set", "/p", "LINE=", "&", "call", "echo", "got:%LINE%"],
        "read LINE; echo got:$LINE",
    );
    let mut child = spawned(&lab, args).await;
    child.write(b"hello\n").await.unwrap();
    child.close_stdin();
    assert!(child.write(b"more").await.is_err(), "closed");
    let out = read_to_end(&mut child, Output::Stdout).await;
    assert_eq!(String::from_utf8_lossy(&out).trim(), "got:hello");
    assert_eq!(child.wait().await.exit_code, Some(0));
}

#[tokio::test]
async fn a_kill_ends_the_whole_tree_and_removes_its_folders() {
    let lab = lab();
    // The shell starts a long-lived child that holds the output open: the output ends only
    // when that grandchild is gone too.
    let args = script(
        &["echo", "started", "&", "ping", "-n", "120", "127.0.0.1"],
        "echo started; sleep 120; echo never",
    );
    let mut child = spawned(&lab, args).await;
    let first = child
        .read(Output::Stdout, 1024, Duration::from_secs(20))
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&first).contains("started"));
    assert_eq!(runs_left(&lab), 1);
    let begun = Instant::now();
    let ended = child.kill().await;
    assert!(ended.killed && ended.exit_code.is_none(), "{ended:?}");
    assert_eq!(
        runs_left(&lab),
        0,
        "its folders are removed when kill returns"
    );
    let rest = read_to_end(&mut child, Output::Stdout).await;
    assert!(!String::from_utf8_lossy(&rest).contains("never"));
    assert!(
        begun.elapsed() < Duration::from_secs(15),
        "the output ended with the tree: {:?}",
        begun.elapsed()
    );
    assert_eq!(child.kill().await, ended, "a second kill says how it ended");
    let lines = lab.captured.lines();
    assert!(
        lines
            .last()
            .is_some_and(|l| l.contains("killed by the plugin")),
        "{lines:?}"
    );
}

#[tokio::test]
async fn a_dropped_child_is_killed_and_its_place_freed() {
    let lab = lab();
    let args = script(&["ping", "-n", "120", "127.0.0.1"], "sleep 120");
    let mut children = Vec::new();
    for _ in 0..crate::broker::MAX_RUNS {
        children.push(spawned(&lab, args.clone()).await);
    }
    let busy = spawn(&lab.broker, request(&shell().0.name, args.clone())).await;
    assert!(matches!(busy, Err(RunError::Busy)), "{:?}", busy.err());
    drop(children);
    // Each supervisor kills its tree, removes its folders and frees its place.
    let begun = Instant::now();
    while runs_left(&lab) > 0 || lab.broker.runs.available_permits() < crate::broker::MAX_RUNS {
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "still {} runs",
            runs_left(&lab)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut again = spawned(&lab, args).await;
    assert!(again.kill().await.killed);
}

#[tokio::test]
async fn a_timeout_kills_the_tree() {
    let lab = lab();
    let mut command = request(
        &shell().0.name,
        script(&["ping", "-n", "120", "127.0.0.1"], "sleep 120"),
    );
    command.timeout_ms = Some(300);
    let mut child = spawn(&lab.broker, command).await.unwrap();
    let ended = child.wait().await;
    assert!(ended.timed_out && !ended.killed, "{ended:?}");
    assert_eq!(runs_left(&lab), 0);
}

/// When the runner ends, its programs end with it, folders removed, and no run starts after.
#[tokio::test]
async fn stopping_the_runner_kills_its_programs_and_refuses_new_ones() {
    let lab = lab();
    let mut child = spawned(
        &lab,
        script(&["ping", "-n", "30", "127.0.0.1", ">nul"], "sleep 30"),
    )
    .await;
    let start = Instant::now();
    crate::child::stop_all(&lab.broker, Duration::from_secs(20)).await;
    assert!(start.elapsed() < Duration::from_secs(15));
    let ended = child.status().unwrap();
    assert!(ended.killed);
    assert_eq!(runs_left(&lab), 0, "its folders are removed");
    let refused = spawn(
        &lab.broker,
        request(&shell().0.name, script(&["echo"], "true")),
    )
    .await;
    assert!(matches!(&refused, Err(RunError::Failed(why)) if why.contains("stopping")));
    child.wait().await;
}

/// A granted program that is a batch file (npm's `.cmd` shims, `pnpm.cmd`) runs: a plugin's
/// program asks for no extra pipe, so it goes through the standard library's spawn, not this
/// workspace's own command line (`papote-process`'s `windows/block.rs`, which refuses batch
/// files). The standard library runs it with `cmd.exe /c` and quotes each argument for it
/// (CVE-2024-24576): what an argument holds after `&` stays text, and no second command runs.
#[cfg(windows)]
#[tokio::test]
async fn a_batch_file_program_gets_its_arguments_as_text() {
    let lab = lab();
    let shim = lab.data.join("x.cmd");
    std::fs::write(&shim, "@echo off\r\necho ARGS=%*\r\n").unwrap();
    lab.broker.set_programs(vec![
        shell().0,
        GrantedProgram {
            name: "x".into(),
            path: Some(shim),
        },
    ]);
    let args = [
        "a&whoami",
        r#"say "quoted""#,
        "b&type nul>injected.txt",
        "%PATH%",
    ];
    let mut child = spawn(
        &lab.broker,
        request("x", args.iter().map(|a| (*a).to_owned()).collect()),
    )
    .await
    .unwrap();
    let out = String::from_utf8_lossy(&read_to_end(&mut child, Output::Stdout).await).into_owned();
    let err = String::from_utf8_lossy(&read_to_end(&mut child, Output::Stderr).await).into_owned();
    assert_eq!(child.wait().await.exit_code, Some(0), "{err}");
    // Each argument one quoted word, `"` doubled as cmd.exe reads it, `%PATH%` not expanded.
    assert_eq!(
        out.trim_end(),
        r#"ARGS="a&whoami" "say ""quoted""" "b&type nul>injected.txt" "%PATH%""#
    );
    assert_eq!(out.lines().count(), 1, "whoami wrote nothing: {out}");
    let cwd = lab._dir.path().join("ws");
    assert!(!cwd.join("injected.txt").exists(), "type did not run");
}
