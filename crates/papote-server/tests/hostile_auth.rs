//! Getting past the WebSocket's door without the right to: `Host`, `Origin` and token tricks
//! (case, trailing dots, ports, other spellings of loopback, a token cut short or padded),
//! handshakes with headers missing, clients that are not WebSocket clients, and the sidecar's
//! command line (wiki: Backend design, Local API security and As built in the MVP: starting the
//! sidecar).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_server::auth::{Gate, PROTOCOL, TOKEN_PREFIX, Token};
use papote_server::config;
use serde_json::json;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const T: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const PORT: u16 = 4100;
const HOST: &str = "127.0.0.1:4100";
const ORIGIN_OK: &str = "http://tauri.localhost";

fn gate() -> Gate {
    Gate::local(
        PORT,
        Token::parse(T).unwrap(),
        papote_server::auth::TAURI_ORIGINS
            .iter()
            .map(|o| (*o).to_owned())
            .collect(),
    )
}

fn protocols(token: &str) -> String {
    format!("{PROTOCOL}, {TOKEN_PREFIX}{token}")
}

fn status(host: Option<&str>, origin: Option<&str>, protocols: Option<&str>) -> u16 {
    match gate().check(host, origin, protocols) {
        Ok(_) => 101,
        Err(refusal) => {
            assert!(
                !refusal.reason.contains(T),
                "the token is never in a log line"
            );
            refusal.status
        }
    }
}

#[test]
fn only_the_exact_host_passes() {
    let p = protocols(T);
    assert_eq!(status(Some(HOST), Some(ORIGIN_OK), Some(&p)), 101);
    for host in [
        "127.0.0.1:4100.",
        "127.0.0.1:04100",
        " 127.0.0.1:4100",
        "127.0.0.1:4100 ",
        "127.0.0.1",
        "127.0.0.1:4101",
        "127.0.0.2:4100",
        "localhost:4100",
        "LOCALHOST:4100",
        "[::1]:4100",
        "127.1:4100",
        "2130706433:4100",
        "0x7f.0.0.1:4100",
        "127.0.0.1:4100@evil.example",
        "evil.example",
        "",
    ] {
        assert_eq!(
            status(Some(host), Some(ORIGIN_OK), Some(&p)),
            403,
            "{host:?}"
        );
    }
    assert_eq!(status(None, Some(ORIGIN_OK), Some(&p)), 403);
}

#[test]
fn only_the_listed_origins_pass() {
    let p = protocols(T);
    assert_eq!(status(Some(HOST), Some("tauri://localhost"), Some(&p)), 101);
    for origin in [
        "http://tauri.localhost.",
        "HTTP://TAURI.LOCALHOST",
        "http://Tauri.localhost",
        "http://tauri.localhost:80",
        "http://tauri.localhost/",
        "https://tauri.localhost",
        "http://tauri.localhost.evil.example",
        "http://evil.example#http://tauri.localhost",
        "http://tauri.localhost, http://evil.example",
        "null",
        "file://",
        "",
    ] {
        assert_eq!(
            status(Some(HOST), Some(origin), Some(&p)),
            403,
            "{origin:?}"
        );
    }
    assert_eq!(status(Some(HOST), None, Some(&p)), 403);
}

#[test]
fn only_the_whole_token_beside_the_protocol_passes() {
    let ok = |p: &str| status(Some(HOST), Some(ORIGIN_OK), Some(p));
    assert_eq!(
        ok(&format!("{TOKEN_PREFIX}{T},{PROTOCOL}")),
        101,
        "any order, no space"
    );
    assert_eq!(
        ok(&format!(
            "{PROTOCOL}, {TOKEN_PREFIX}{}, {TOKEN_PREFIX}{T}",
            "f".repeat(64)
        )),
        101
    );
    for p in [
        format!("{PROTOCOL}, TOKEN.{T}"),
        format!("{PROTOCOL}, token.{}", T.to_uppercase()),
        format!("{PROTOCOL}, token.{T}0"),
        format!("{PROTOCOL}, token.{}", &T[..63]),
        format!("{PROTOCOL}, token. {T}"),
        format!("{PROTOCOL}, token."),
        format!("{PROTOCOL}, {T}"),
        format!("{PROTOCOL}; token.{T}"),
        format!("papote.v2, token.{T}"),
        format!("papote.v1x, token.{T}"),
        format!("token.{T}"),
        PROTOCOL.to_owned(),
        String::new(),
    ] {
        assert_eq!(ok(&p), 401, "{p:?}");
    }
    assert_eq!(status(Some(HOST), Some(ORIGIN_OK), None), 401);
}

#[test]
fn tokens_of_the_wrong_shape_are_refused_at_start() {
    assert!(
        Token::parse(&format!("{T}\n")).is_ok(),
        "the stdin line's end is trimmed"
    );
    for bad in [
        &T[..31],
        &"a".repeat(129),
        "g".repeat(32).as_str(),
        "٠".repeat(32).as_str(),
        "",
        "0123456789abcdef 0123456789abcdef",
    ] {
        assert!(Token::parse(bad).is_err(), "{bad:?}");
    }
    assert!(Token::parse(&"a".repeat(32)).is_ok() && Token::parse(&"a".repeat(128)).is_ok());
}

/// Sends `request` as raw bytes and returns the HTTP status the server answers (0: no answer).
async fn raw(port: u16, request: &[u8]) -> u16 {
    let mut sock = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    sock.write_all(request).await.unwrap();
    let mut buf = vec![0u8; 1024];
    let n = tokio::time::timeout(Duration::from_secs(5), sock.read(&mut buf))
        .await
        .expect("the server hung on a bad handshake")
        .unwrap_or(0);
    let text = String::from_utf8_lossy(&buf[..n]);
    text.split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn upgrade(port: u16, extra: &str) -> Vec<u8> {
    format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n",
        crate::remote_harness::ws_key()
    )
    .into_bytes()
}

#[tokio::test]
async fn handshakes_missing_a_header_or_not_websocket_at_all_are_refused() {
    let (port, _) = start().await;
    let proto = format!("Sec-WebSocket-Protocol: {}\r\n", protocols(TOKEN));
    let origin = format!("Origin: {ORIGIN}\r\n");
    assert_eq!(
        raw(port, &upgrade(port, &format!("{origin}{proto}"))).await,
        101
    );
    assert_eq!(raw(port, &upgrade(port, &proto)).await, 403, "no Origin");
    assert_eq!(raw(port, &upgrade(port, &origin)).await, 401, "no token");

    // Plain HTTP, garbage, and a client that hangs up mid-handshake: refused or dropped.
    assert_ne!(raw(port, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").await, 101);
    assert_ne!(
        raw(
            port,
            b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03garbage\r\n\r\n"
        )
        .await,
        101
    );
    {
        let mut half = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        half.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.")
            .await
            .unwrap();
    }
    // The server still serves a proper client.
    let mut c = Client::connect(port).await;
    c.hello().await;
    assert!(c.call("workspace.list", json!({})).await["result"].is_object());
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn the_command_line_refuses_what_it_does_not_know() {
    for bad in [
        args(&["--data-dir", "d", "--port", "65536"]),
        args(&["--data-dir", "d", "--port", "-1"]),
        args(&["--data-dir", "d", "--port", "0x10"]),
        args(&["--data-dir", "d", "--port=4100"]),
        args(&["--data-dir=d"]),
        args(&["--Data-Dir", "d"]),
        args(&["--data-dir", "d", "--provider", "Demo"]),
        args(&["--data-dir", "d", "--token", T]),
        args(&["--data-dir", "d", "--port"]),
        args(&["d"]),
    ] {
        assert!(config::parse(bad.clone(), None).is_err(), "{bad:?}");
    }
    // A value that looks like a flag is a value: `--data-dir --port` names a folder.
    let odd = config::parse(args(&["--data-dir", "--port"]), None).unwrap();
    assert_eq!(odd.data_dir, std::path::PathBuf::from("--port"));
    assert_eq!(odd.port, 0);
}

/// The server's cap on connections that have not passed the handshake (`connection::MAX_UNAUTHENTICATED`).
const UNAUTHENTICATED_CAP: usize = 256;

/// Whether `stream` was closed by the server (EOF or a reset) within two seconds.
async fn closed_by_server(stream: &mut TcpStream) -> bool {
    let mut byte = [0u8; 1];
    match tokio::time::timeout(Duration::from_secs(2), stream.read(&mut byte)).await {
        Ok(Ok(0) | Err(_)) => true,
        Ok(Ok(_)) | Err(_) => false,
    }
}

#[tokio::test]
async fn idle_connections_over_the_cap_give_their_seats_up_and_the_seats_come_back() {
    let (port, _provider) = start().await;
    let mut idle = Vec::new();
    for _ in 0..UNAUTHENTICATED_CAP {
        idle.push(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
    }
    // The accept loop takes the seats in order: the next connection finds none, so the oldest
    // idle one (which has sent no request) is closed and the newcomer holds its seat.
    let mut over = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    assert!(
        closed_by_server(&mut idle[0]).await,
        "the oldest idle connection kept its seat for a newcomer"
    );
    assert!(
        !closed_by_server(&mut over).await,
        "the newcomer was closed instead of the oldest idle one"
    );

    // Hanging up frees the seats: a real client gets in again.
    drop(idle);
    let mut seat_back = false;
    for _ in 0..50 {
        if open(port, None, ORIGIN, TOKEN).await.is_ok() {
            seat_back = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        seat_back,
        "no seat came back after the idle connections closed"
    );
}
