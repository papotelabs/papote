//! A program writing several MB to its terminal while the reader is slow: no byte is lost and
//! nothing deadlocks (Terminal plugin build order, step 2). On both platforms; the program is
//! this test binary, run as [`flood_helper`].

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod pty_common;

use papote_process::Spec;
use papote_process::pty::{PtySize, spawn};
use pty_common::strip;
use std::io::Write;
use std::time::Duration;
use tokio::io::AsyncReadExt;

/// Set in the environment of the helper the flood test starts.
const HELPER: &str = "PAPOTE_PTY_FLOOD_HELPER";
/// Lines the helper writes: 80,000 of 71 bytes, about 5.7 MB before the terminal's own bytes.
const LINES: u32 = 80_000;
/// Shorter than the terminal's 80 columns, so no line wraps.
const FILL: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123";
/// The whole run, flood and slow reading included.
const RUN_LIMIT: Duration = Duration::from_secs(300);

/// Run only by [`a_flood_read_slowly_loses_nothing_and_ends`], as the program on the terminal.
#[test]
#[ignore = "the flood test's program, run by it"]
fn flood_helper() {
    if std::env::var_os(HELPER).is_none() {
        return;
    }
    let mut out = std::io::stdout().lock();
    for i in 0..LINES {
        writeln!(out, "flood {i:07} {FILL}").unwrap();
    }
    writeln!(out, "flood-done").unwrap();
    out.flush().unwrap();
}

/// The numbers of the `flood NNNNNNN` lines in `text`, in order.
fn numbers(text: &str) -> Vec<u32> {
    text.match_indices("flood ")
        .filter_map(|(at, _)| text.get(at + 6..at + 13)?.parse().ok())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_flood_read_slowly_loses_nothing_and_ends() {
    let spec = Spec::new(std::env::current_exe().unwrap())
        .args(["flood_helper", "--exact", "--ignored", "--nocapture"])
        .env(HELPER, "1");
    let mut pty = spawn(&spec, PtySize { cols: 80, rows: 25 }).unwrap();
    let mut reader = pty.take_reader().unwrap();
    // Kept open until the end: on Windows a closed input may end the console early.
    let _input = pty.take_writer().unwrap();

    let run = async {
        // Slow: the terminal's buffers fill and the program blocks on its writes, at the start
        // and every 256 KiB.
        let mut bytes = Vec::new();
        let mut buf = [0u8; 4096];
        let mut since_pause = 0;
        tokio::time::sleep(Duration::from_millis(500)).await;
        loop {
            let n = reader.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            since_pause += n;
            if since_pause >= 256 * 1024 {
                since_pause = 0;
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }
        let status = pty.wait().await.unwrap();
        (bytes, status)
    };
    let (bytes, status) = tokio::time::timeout(RUN_LIMIT, run)
        .await
        .expect("the flood ends: no deadlock between the program and the slow reader");
    assert!(status.success(), "the program ended well: {status:?}");

    let text = strip(&String::from_utf8_lossy(&bytes));
    let seen = numbers(&text);
    let first_gap = seen
        .iter()
        .enumerate()
        .find(|(i, n)| u32::try_from(*i).unwrap() != **n)
        .map(|(i, n)| (i, *n));
    assert_eq!(
        first_gap,
        None,
        "every line arrives once, in order ({} bytes read)",
        bytes.len()
    );
    assert_eq!(seen.len(), LINES as usize, "every line arrives");
    assert!(text.contains("flood-done"), "and the last one");
}
