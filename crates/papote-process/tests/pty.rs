//! Programs on a pseudo-terminal ([`papote_process::pty`]), against `cmd` on Windows; the Unix
//! side is proved by `pty_unix.rs`, the flood on both by `pty_flood.rs`.

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

mod pty_common;

use papote_process::pty::{PtySize, spawn};
use papote_process::{Io, ProcessError, Spec};
use pty_common::{LIMIT, start, type_line};

fn cmd() -> Spec {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    Spec::new(format!(r"{root}\System32\cmd.exe")).args(["/D", "/Q", "/K"])
}

#[tokio::test]
async fn typed_input_reaches_the_program_and_its_output_comes_back() {
    let folder = tempfile::tempdir().unwrap();
    let spec = cmd()
        .env("PAPOTE_PTY_MARK", "round-trip-ok")
        .cwd(folder.path());
    let wide = PtySize {
        cols: 250,
        rows: 30,
    };
    let (mut pty, screen, mut input, reading) = start(&spec, wide);
    type_line(&mut input, "echo %PAPOTE_PTY_MARK% & cd").await;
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
        .expect("the output ends once the program has exited")
        .unwrap();
}

#[tokio::test]
async fn a_resize_reaches_the_program() {
    let (pty, screen, mut input, _reading) = start(&cmd(), PtySize { cols: 80, rows: 25 });
    type_line(&mut input, "mode con").await;
    let after = screen.wait_for(0, "Columns:").await;
    let first = screen.text()[after..].trim_start().to_owned();
    assert!(first.starts_with("80"), "80 columns at first: {first:?}");

    pty.resize(PtySize {
        cols: 132,
        rows: 40,
    })
    .unwrap();
    // The console repaints on a resize, which may write the old screen again: the second
    // report is found after its own marker. The caret, which `cmd` drops, keeps the marker out
    // of the typed line's echo; the marker is not looked for with the line break after it,
    // which a repaint may draw as a cursor move.
    type_line(&mut input, "echo resi^zed& mode con").await;
    let after = screen.wait_for(after, "resized").await;
    let after = screen.wait_for(after, "Lines:").await;
    let lines = screen.text()[after..].trim_start().to_owned();
    assert!(lines.starts_with("40"), "40 lines after: {lines:?}");
    let after = screen.wait_for(after, "Columns:").await;
    let cols = screen.text()[after..].trim_start().to_owned();
    assert!(cols.starts_with("132"), "132 columns after: {cols:?}");
}

#[tokio::test]
async fn kill_ends_the_tree_and_the_output() {
    let (mut pty, screen, mut input, reading) = start(&cmd(), PtySize { cols: 80, rows: 25 });
    // `cmd` starting `cmd` starting `ping`: two levels under the program.
    type_line(&mut input, "cmd /D /C ping -n 120 127.0.0.1").await;
    screen.wait_for(0, "Pinging").await;
    tokio::time::timeout(LIMIT, pty.kill())
        .await
        .unwrap()
        .unwrap();
    assert!(pty.try_wait().unwrap().is_some(), "the program has ended");
    tokio::time::timeout(LIMIT, reading)
        .await
        .expect("the output ends once the tree is killed")
        .unwrap();
    // The grandchild's end is proved by the crate's own tests, which can see the job; here the
    // terminal's end is: no more output, and no resize.
    assert!(pty.resize(PtySize { cols: 90, rows: 25 }).is_err());
}

#[tokio::test]
async fn a_hangup_ends_the_program_and_the_output() {
    let (mut pty, screen, mut input, reading) = start(&cmd(), PtySize { cols: 80, rows: 25 });
    type_line(&mut input, "echo ready").await;
    screen.wait_for(0, "ready\r\n").await;
    pty.hangup().unwrap();
    tokio::time::timeout(LIMIT, pty.wait())
        .await
        .expect("cmd leaves once its console is closed")
        .unwrap();
    tokio::time::timeout(LIMIT, reading)
        .await
        .expect("the output ends once the console is closed")
        .unwrap();
    pty.hangup().expect("a second hangup does nothing");
}

#[test]
fn a_spec_with_streams_or_a_size_out_of_range_is_refused() {
    let piped = cmd().stdout(Io::Piped);
    let size = PtySize { cols: 80, rows: 25 };
    assert!(matches!(
        spawn(&piped, size),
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
            spawn(&cmd(), bad),
            Err(ProcessError::Spawn { source, .. }) if source.kind() == std::io::ErrorKind::InvalidInput
        ));
    }
}
