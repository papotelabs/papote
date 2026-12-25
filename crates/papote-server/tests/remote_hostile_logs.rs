//! What the real `papote-server` binary prints, standard output and standard error, while it is
//! attacked: no line may hold the access key, a session, or a credential an attacker sent.
//! Started as the app starts it (the key on stdin), as a remote backend on 127.0.0.1.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common::TOKEN;
use crate::remote_harness::ws_key;
use papote_process::{Io, Spec, Supervised};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

struct Running {
    child: Supervised,
    stdin: Option<papote_process::ChildStdin>,
    out: Arc<Mutex<Vec<String>>>,
    readers: Vec<JoinHandle<()>>,
    port: u16,
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

/// Reads `pipe` line by line into `out`, telling `ready` of the server's first verdict.
fn collect(
    pipe: impl AsyncRead + Unpin + Send + 'static,
    out: Arc<Mutex<Vec<String>>>,
    ready: mpsc::UnboundedSender<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut lines = BufReader::new(pipe).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if line.contains("\"event\":\"ready\"") {
                let _ = ready.send(true);
            } else if line.contains("\"event\":\"failed\"") {
                let _ = ready.send(false);
            }
            out.lock().unwrap().push(line);
        }
    })
}

async fn start(dir: &std::path::Path) -> Running {
    let port = free_port();
    let plugins = dir.join("plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    let spec = Spec::new(env!("CARGO_BIN_EXE_papote-server"))
        .arg("--data-dir")
        .arg(dir.join("data"))
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .arg("--public-origin")
        .arg(format!("http://127.0.0.1:{port}"))
        .arg("--plugins-dir")
        .arg(&plugins)
        .args(["--experimental", "remote-backend"])
        .args(["--provider", "demo", "--exit-on-stdin-close"])
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Piped);
    let mut child = papote_process::spawn(&spec).unwrap();
    let mut stdin = child.take_stdin().unwrap();
    stdin.write_all(TOKEN.as_bytes()).await.unwrap();
    stdin.write_all(b"\n").await.unwrap();
    stdin.flush().await.unwrap();
    let out: Arc<Mutex<Vec<String>>> = Arc::default();
    let (ready_tx, mut ready_rx) = mpsc::unbounded_channel::<bool>();
    let from_stdout = collect(child.take_stdout().unwrap(), out.clone(), ready_tx.clone());
    let from_stderr = collect(child.take_stderr().unwrap(), out.clone(), ready_tx);
    let ready = tokio::time::timeout(Duration::from_secs(120), ready_rx.recv()).await;
    let started = matches!(ready, Ok(Some(true)));
    assert!(
        started,
        "the server did not start: {:?}",
        out.lock().unwrap()
    );
    Running {
        child,
        stdin: Some(stdin),
        out,
        readers: vec![from_stdout, from_stderr],
        port,
    }
}

async fn http(port: u16, request: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let _ = s.write_all(request.as_bytes()).await;
    let mut all = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(8), s.read_to_end(&mut all)).await;
    String::from_utf8_lossy(&all).into_owned()
}

#[tokio::test]
async fn nothing_the_server_prints_holds_a_key_a_session_or_a_guess() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = start(dir.path()).await;
    let port = server.port;
    let host = format!("127.0.0.1:{port}");
    let origin = format!("http://{host}");
    let guess = "ab".repeat(32);
    let post = |key: &str, extra: &str| {
        let body = json!({ "key": key }).to_string();
        format!(
            "POST /papote/session HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\n{extra}\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    };
    let upgrade = |protocols: &str, origin: &str| {
        format!(
            "GET / HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\
             Origin: {origin}\r\nSec-WebSocket-Protocol: {protocols}\r\n\r\n",
            ws_key()
        )
    };
    // The right key first, for a session; then failures of every kind until the address is blocked.
    let signed = http(port, &post(TOKEN, "")).await;
    assert!(signed.starts_with("HTTP/1.1 200"), "{signed}");
    let body = signed.split("\r\n\r\n").nth(1).unwrap();
    let session = serde_json::from_str::<serde_json::Value>(body).unwrap()["session"]
        .as_str()
        .unwrap()
        .to_owned();
    let opened = http(
        port,
        &upgrade(&format!("papote.v1, token.{session}"), &origin),
    )
    .await;
    assert!(opened.starts_with("HTTP/1.1 101"), "{opened}");
    for _ in 0..8 {
        http(port, &post(&guess, "")).await;
    }
    http(
        port,
        &upgrade(&format!("papote.v1, token.{guess}"), &origin),
    )
    .await;
    http(
        port,
        &upgrade(
            &["papote.v1, token.", TOKEN].concat(),
            "https://evil.example",
        ),
    )
    .await;
    http(
        port,
        &format!("DELETE /papote/session HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nAuthorization: Bearer {guess}\r\n\r\n"),
    )
    .await;
    http(
        port,
        &format!("GET / HTTP/1.1\r\nHost: {host}\r\nX-Token: {guess}\r\n\x01\r\n\r\n"),
    )
    .await;
    http(
        port,
        &format!("GET /{guess} HTTP/1.1\r\nHost: evil-{guess}.example\r\n\r\n"),
    )
    .await;
    let ended = http(
        port,
        &format!("DELETE /papote/session HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nAuthorization: Bearer {session}\r\n\r\n"),
    )
    .await;
    // The address was blocked by the failures: the sign-out is refused too, which is fine here.
    assert!(
        ended.starts_with("HTTP/1.1 204") || ended.starts_with("HTTP/1.1 429"),
        "{ended}"
    );
    // Stop it the way the app does and read all it said.
    drop(server.stdin.take());
    let status = server.child.wait().await;
    // The pipes close with the process: the readers end having read every line.
    for reader in server.readers {
        let _ = reader.await;
    }
    assert!(status.is_ok());
    let all = server.out.lock().unwrap().join("\n");
    assert!(
        all.contains("papote-server:"),
        "the log is empty: nothing was checked"
    );
    assert!(
        all.contains("blocked for"),
        "the block was not logged: {all}"
    );
    assert!(
        !all.contains(TOKEN),
        "the access key is in the server's output"
    );
    assert!(
        !all.contains(&session),
        "a session is in the server's output"
    );
    assert!(
        !all.contains(&guess),
        "a credential an attacker sent is in the server's output"
    );
}
