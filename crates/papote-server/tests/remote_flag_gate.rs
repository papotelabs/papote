//! The real `papote-server` binary and the experimental `remoteBackend` flag: remote mode
//! starts only with the flag on in `experimental.json` or `--experimental remote-backend`; the
//! local sidecar needs neither.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common::TOKEN;
use papote_process::{Io, Spec};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

/// Starts the server over a fresh data folder holding `file` as `experimental.json` (when
/// given) with `extra` after the arguments of a remote start on 127.0.0.1; answers whether it
/// reached `ready`, and what it said on `failed`.
async fn start(file: Option<&str>, extra: &[&str], remote: bool) -> (bool, String) {
    start_keyed(file, extra, remote, TOKEN).await
}

/// [`start`] with `key` as the first line of standard input.
async fn start_keyed(
    file: Option<&str>,
    extra: &[&str],
    remote: bool,
    key: &str,
) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    if let Some(text) = file {
        std::fs::write(data.join("experimental.json"), text).unwrap();
    }
    let port = free_port();
    let mut spec = Spec::new(env!("CARGO_BIN_EXE_papote-server"))
        .arg("--data-dir")
        .arg(&data)
        .args(["--provider", "demo", "--exit-on-stdin-close"]);
    spec = if remote {
        let public = format!("http://127.0.0.1:{port}");
        spec.args(["--listen", &format!("127.0.0.1:{port}")])
            .args(["--public-origin", &public])
    } else {
        spec.args(["--port", &port.to_string()])
    };
    let spec = spec
        .args(extra)
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Piped);
    let mut child = papote_process::spawn(&spec).unwrap();
    let mut stdin = child.take_stdin().unwrap();
    // The refusal comes before the key is read: the pipe may already be closed.
    let _ = stdin.write_all(format!("{key}\n").as_bytes()).await;
    let _ = stdin.flush().await;
    let mut lines = BufReader::new(child.take_stdout().unwrap()).lines();
    let verdict = tokio::time::timeout(Duration::from_secs(120), async {
        while let Ok(Some(line)) = lines.next_line().await {
            if line.contains("\"event\":\"ready\"") {
                return (true, line);
            }
            if line.contains("\"event\":\"failed\"") {
                return (false, line);
            }
        }
        (false, "the server's output ended".to_owned())
    })
    .await
    .expect("the server gave no verdict");
    drop(stdin);
    let _ = child.wait().await;
    verdict
}

#[tokio::test]
async fn remote_mode_is_refused_while_the_flag_is_off_and_says_what_to_do() {
    for file in [None, Some("{\"remoteBackend\":false}"), Some("{}")] {
        let (started, said) = start(file, &[], true).await;
        assert!(!started, "{file:?}: {said}");
        assert!(said.contains("--experimental remote-backend"), "{said}");
        assert!(said.contains("Settings › Experimental"), "{said}");
    }
}

#[tokio::test]
async fn remote_mode_starts_with_the_flag_in_the_file_or_on_the_command_line() {
    let (started, said) = start(Some("{\"remoteBackend\":true}"), &[], true).await;
    assert!(started, "the file: {said}");
    let (started, said) = start(None, &["--experimental", "remote-backend"], true).await;
    assert!(started, "the command line: {said}");
}

#[tokio::test]
async fn a_remote_backend_refuses_a_key_that_is_plainly_not_random_and_the_sidecar_does_not() {
    let flag = ["--experimental", "remote-backend"];
    let weak = ["0".repeat(64), "ab".repeat(32), "12345678".repeat(8)];
    for key in &weak {
        let (started, said) = start_keyed(None, &flag, true, key).await;
        assert!(!started, "a weak key started a remote backend");
        assert!(said.contains("openssl rand -hex 32"), "{said}");
        assert!(!said.contains(&key[..32]), "the refusal shows the key");
    }
    // The sidecar's token is made by the app: any well-formed one is taken.
    let (started, said) = start_keyed(None, &[], false, &weak[0]).await;
    assert!(started, "{said}");
    // A random-looking key starts the remote backend.
    let (started, said) = start_keyed(None, &flag, true, TOKEN).await;
    assert!(started, "{said}");
}

#[tokio::test]
async fn the_local_sidecar_needs_no_flag_and_an_unknown_name_is_refused() {
    let (started, said) = start(None, &[], false).await;
    assert!(started, "{said}");
    let (started, said) = start(None, &["--experimental", "teleport"], false).await;
    assert!(!started && said.contains("unknown experimental"), "{said}");
}
