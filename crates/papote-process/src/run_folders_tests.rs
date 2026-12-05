// A broken setup panics: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::{Io, Spec, Supervised, spawn};

/// The platform shell running `windows` or `unix`, with no pipes.
fn shell(windows: &[&str], unix: &str) -> Spec {
    let spec = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        Spec::new(format!(r"{root}\System32\cmd.exe"))
            .args(["/D", "/C"])
            .args(windows)
    } else {
        Spec::new("/bin/sh").args(["-c", unix])
    };
    spec.stdin(Io::Null).stdout(Io::Null).stderr(Io::Null)
}

/// A process that ran and ended: its id names no process now.
async fn dead_pid() -> u32 {
    let mut child = spawn(&shell(&["exit", "0"], "exit 0")).unwrap();
    let pid = child.id().unwrap();
    child.wait().await.unwrap();
    pid
}

/// A process that lives until dropped.
fn live() -> (Supervised, u32) {
    let child = spawn(&shell(&["ping", "-n", "60", "127.0.0.1"], "sleep 60")).unwrap();
    let pid = child.id().unwrap();
    (child, pid)
}

/// A run folder named `name` under `runs`, with a file in its home.
fn made(runs: &Path, name: &str) -> PathBuf {
    let folder = runs.join(name);
    std::fs::create_dir_all(folder.join("home")).unwrap();
    std::fs::write(folder.join("home").join("left.txt"), b"x").unwrap();
    folder
}

#[test]
fn names_carry_this_process() {
    let name = run_folder_name(7);
    assert_eq!(owner_of(&name), Some(std::process::id()));
    assert_eq!(name, format!("{}-7", std::process::id()));
}

#[test]
fn only_pid_dash_counter_names_are_run_folders() {
    assert_eq!(owner_of("123-0"), Some(123));
    for name in [
        "papote", "123", "123-", "-1", "a-1", "1-b", "1-2-3", "+1-2", "1--2",
    ] {
        assert_eq!(owner_of(name), None, "{name}");
    }
}

#[tokio::test]
async fn this_process_is_running_and_an_ended_one_is_not() {
    assert!(is_running(std::process::id()));
    assert!(!is_running(dead_pid().await));
    assert!(!is_running(0));
}

#[tokio::test]
async fn a_dead_owners_folder_goes_and_live_ones_stay() {
    let dir = tempfile::tempdir().unwrap();
    let runs = dir.path();
    let (_child, live_pid) = live();
    let stale = made(runs, &format!("{}-3", dead_pid().await));
    let mine = made(runs, &run_folder_name(0));
    let other = made(runs, &format!("{live_pid}-0"));
    let foreign = made(runs, "papote");
    let file = runs.join(format!("{}-9", dead_pid().await));
    std::fs::write(&file, b"not a folder").unwrap();

    let swept = sweep(runs);

    assert_eq!(swept.removed, vec![stale.clone()]);
    assert!(swept.failed.is_empty(), "{:?}", swept.failed);
    assert!(!stale.exists());
    for kept in [&mine, &other, &foreign, &file] {
        assert!(kept.exists(), "{} was removed", kept.display());
    }
}

#[test]
fn a_missing_folder_is_an_empty_sweep() {
    let dir = tempfile::tempdir().unwrap();
    let swept = sweep(&dir.path().join("absent"));
    assert!(swept.removed.is_empty() && swept.failed.is_empty());
}
