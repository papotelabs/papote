//! A tree's memory, read and (Windows) capped. The child is this test binary itself, running
//! [`allocate`], which takes and touches as many MiB as `PAPOTE_ALLOC_MIB` says, then says
//! `ready` and waits to be killed: no program the machine may lack.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use papote_process::{Io, Spec, Supervised, spawn};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};

const MIB: u64 = 1024 * 1024;

/// What [`allocate`] says once its memory is taken.
const READY: &str = "papote-alloc-ready";

/// The exit code of [`allocate`] when the memory is refused.
const REFUSED: i32 = 3;

/// The child's part: run only as a child, with `PAPOTE_ALLOC_MIB` set.
#[test]
#[ignore = "the child of the tests below; does nothing run alone"]
fn allocate() {
    let Some(mib) = std::env::var("PAPOTE_ALLOC_MIB")
        .ok()
        .and_then(|m| m.parse::<usize>().ok())
    else {
        return;
    };
    let mut held: Vec<u8> = Vec::new();
    if held.try_reserve_exact(mib << 20).is_err() {
        std::process::exit(REFUSED);
    }
    // Touched, so it is resident on Unix too.
    held.resize(mib << 20, 1);
    println!("{READY}");
    std::thread::sleep(Duration::from_secs(60));
    std::hint::black_box(&held);
}

fn allocating(mib: u64) -> Spec {
    Spec::new(std::env::current_exe().unwrap())
        .args(["--exact", "allocate", "--ignored", "--nocapture"])
        .env("PAPOTE_ALLOC_MIB", mib.to_string())
        .stdout(Io::Piped)
}

/// Waits for the child's `ready`; false if its output ends first.
async fn ready(child: &mut Supervised) -> bool {
    let mut lines = BufReader::new(child.take_stdout().unwrap()).lines();
    let wait = async {
        while let Some(line) = lines.next_line().await.unwrap() {
            if line.trim() == READY {
                return true;
            }
        }
        false
    };
    tokio::time::timeout(Duration::from_secs(60), wait)
        .await
        .expect("the child neither got ready nor ended")
}

#[tokio::test]
async fn the_memory_a_tree_holds_is_read_with_and_without_a_limit() {
    for spec in [allocating(200), allocating(200).memory_limit(2048 * MIB)] {
        let mut child = spawn(&spec).unwrap();
        let meter = child.memory_meter();
        assert!(ready(&mut child).await, "the child got its memory");
        let used = tokio::task::spawn_blocking(move || meter.used())
            .await
            .unwrap()
            .unwrap();
        assert!(
            (200 * MIB..1024 * MIB).contains(&used),
            "{} MiB read",
            used / MIB
        );
        if cfg!(windows) && spec.memory_limit_bytes().is_some() {
            let peak = child.memory_meter().peak().unwrap().unwrap();
            assert!(
                peak >= used,
                "the peak {peak} is at least the reading {used}"
            );
        } else {
            assert_eq!(child.memory_meter().peak().unwrap(), None);
        }
        let meter = child.memory_meter();
        child.kill().await.unwrap();
        drop(child);
        assert_eq!(meter.used().unwrap(), 0, "a dropped tree reads nothing");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn the_job_refuses_an_allocation_past_the_limit() {
    let mut child = spawn(&allocating(512).memory_limit(256 * MIB)).unwrap();
    assert!(!ready(&mut child).await, "the allocation was refused");
    let status = child.wait().await.unwrap();
    assert_eq!(status.code(), Some(REFUSED));
}

#[cfg(windows)]
#[test]
fn a_batch_file_is_refused_under_a_memory_limit() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("run.cmd");
    std::fs::write(&script, "@echo off\r\n").unwrap();
    let refused = spawn(&Spec::new(&script).memory_limit(256 * MIB));
    assert!(
        refused.is_err_and(|e| e.to_string().contains("batch file")),
        "started by this crate's own command line"
    );
}
