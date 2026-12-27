//! The unauthenticated seats (few at once here) after every kind of refusal, and the first bytes of a
//! WebSocket sent in the same segment as its upgrade request (the router has read them off the
//! wire before the handshake: they must not be lost or reordered).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Rig, masked_text_frame};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

/// The seats of the rig in the first test.
const SEATS: usize = 16;

/// Whether the server closed `s` (end or reset) within 1.5 s.
async fn closed(s: &mut TcpStream) -> bool {
    let mut byte = [0u8; 1];
    matches!(
        tokio::time::timeout(Duration::from_millis(1500), s.read(&mut byte)).await,
        Ok(Ok(0) | Err(_))
    )
}

#[tokio::test]
async fn no_kind_of_refusal_keeps_its_seat() {
    let rig = Rig::start(Opts {
        seats: Some(SEATS),
        ..Opts::default()
    })
    .await;
    let origin = rig.origin();
    let wrong = format!("papote.v1, token.{}", "1".repeat(64));
    let right = format!("papote.v1, token.{KEY}");
    let session = rig.session().await;
    let with_session = format!("papote.v1, token.{session}");
    for _ in 0..8 {
        rig.get("/").await;
        rig.get("/../x").await;
        rig.get("/missing.png").await;
        rig.request("PUT", "/", "").await;
        rig.exchange(b"GARBAGE\r\n\r\n").await;
        rig.exchange(b"GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n")
            .await;
        rig.sign_in(&"1".repeat(64)).await;
        rig.post_session("not json", "").await;
        rig.delete_session(Some("Bearer nope")).await;
        let start = format!("GET / HTTP/1.1\r\nHost: {}\r\nX: ", rig.host);
        let exact = format!("{start}{}", "a".repeat(16 * 1024 - start.len()));
        rig.exchange(exact.as_bytes()).await;
        for (host, o, p) in [
            (
                Some(rig.host.as_str()),
                Some(origin.as_str()),
                Some(wrong.as_str()),
            ),
            (
                Some(rig.host.as_str()),
                Some("https://evil.example"),
                Some(right.as_str()),
            ),
            (
                Some("evil.example"),
                Some(origin.as_str()),
                Some(right.as_str()),
            ),
            (Some(rig.host.as_str()), None, None),
            (
                Some(rig.host.as_str()),
                Some(origin.as_str()),
                Some(right.as_str()),
            ),
            (
                Some(rig.host.as_str()),
                Some(origin.as_str()),
                Some(with_session.as_str()),
            ),
        ] {
            let bytes = rig.upgrade_bytes(host, o, p, "");
            let (_, stream) = rig.handshake(&bytes).await;
            drop(stream);
        }
    }
    // All the seats are free: that many idle sockets stay open. One more takes the seat of the
    // oldest, which is closed, and is held itself.
    let mut idle = Vec::new();
    for _ in 0..SEATS {
        idle.push(rig.tcp().await);
    }
    let mut over = rig.tcp().await;
    assert!(
        closed(&mut idle[0]).await,
        "the oldest idle socket kept its seat when the house was full"
    );
    // Together, inside the server's own head deadline: none of these is closed.
    let rest = idle.iter_mut().skip(1).chain(std::iter::once(&mut over));
    let checks = futures_util::future::join_all(rest.map(closed)).await;
    assert_eq!(
        checks.iter().filter(|c| **c).count(),
        0,
        "a seat was missing before they were all taken (one leaked), or the newcomer was dropped"
    );
}

/// A sign-in head costs nothing to send. Sockets that send one and never its body must not hold
/// the seats any more firmly than sockets that say nothing: the oldest gives its seat up.
#[tokio::test]
async fn sign_ins_without_their_body_holding_every_seat_do_not_shut_out_the_person() {
    const FEW: usize = 4;
    // A safety timeout only; and no deadline of the server's ends inside the test, so a
    // connection it closes here was closed for a newcomer.
    const HANG: Duration = Duration::from_secs(60);
    let rig = Rig::start(Opts {
        seats: Some(FEW),
        deadline: Some(HANG),
        body_deadline: Some(HANG),
        ..Opts::default()
    })
    .await;
    // Each from an address of its own, so no address is at its cap.
    let head_only = |n: usize| {
        format!(
            "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n\
             X-Forwarded-For: 198.51.100.{n}\r\nContent-Type: application/json\r\n\
             Content-Length: 80\r\n\r\n",
            rig.host,
            rig.origin()
        )
    };
    let mut waiting = Vec::new();
    for n in 0..FEW {
        let mut s = rig.tcp().await;
        s.write_all(head_only(n).as_bytes()).await.unwrap();
        waiting.push(s);
    }
    for round in 0..FEW * 2 {
        // Every seat is held by a head whose body never comes: the person still signs in.
        let r = rig.sign_in(KEY).await;
        assert_eq!(r.status, 200, "round {round}: {}", r.head);
        // The attacker sends another as the server closes one, and so keeps the seats full.
        let mut s = rig.tcp().await;
        s.write_all(head_only(FEW + round).as_bytes())
            .await
            .unwrap();
        waiting.push(s);
    }
    assert_eq!(rig.ws_status_signed_in().await, 101);
    // The ones given up were the oldest, the first four: their heads were read long ago, and
    // they were closed all the same, without an answer (kept, they would be answered 408 at
    // the body's deadline, which is not reached here).
    for (n, s) in waiting.iter_mut().take(FEW).enumerate() {
        let mut all = Vec::new();
        let read = tokio::time::timeout(HANG, s.read_to_end(&mut all));
        let _ = read
            .await
            .unwrap_or_else(|_| panic!("number {n} kept its seat"));
        assert!(all.is_empty(), "{n}: {}", String::from_utf8_lossy(&all));
    }
}

#[tokio::test]
async fn a_frame_sent_before_the_handshake_ends_is_refused_or_answered_never_lost() {
    let rig = Rig::start(Opts::default()).await;
    let origin = rig.origin();
    let protocols = format!("papote.v1, token.{}", rig.session().await);
    let mut bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), "");
    let hello = json!({ "jsonrpc": "2.0", "id": 7, "method": "hello", "params": { "api": 1 } });
    bytes.extend(masked_text_frame(&hello.to_string()));
    let (reply, stream) = rig.handshake(&bytes).await;
    // The WebSocket library refuses data that comes before the handshake is answered (a client
    // must wait for the 101): the connection is closed. If it were ever accepted, what came
    // with the request must be served, not dropped.
    if reply.status != 101 {
        assert!(reply.status == 0 || reply.status == 400, "{}", reply.head);
        assert_eq!(rig.ws_status_signed_in().await, 101, "the server went on");
        return;
    }
    let mut ws = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
    let answer = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("the frame sent beside the request was lost")
        .unwrap()
        .unwrap();
    let Message::Text(text) = answer else {
        panic!("not text");
    };
    let v: Value = serde_json::from_str(text.as_str()).unwrap();
    assert_eq!(v["id"], 7);
    assert_eq!(v["result"]["api"], 1);
}

#[tokio::test]
async fn bytes_that_follow_a_refused_upgrade_are_never_read_as_a_request() {
    let rig = Rig::start(Opts::default()).await;
    // A refused upgrade (wrong key) with a second, good request behind it on the same socket.
    let origin = rig.origin();
    let wrong = format!("papote.v1, token.{}", "1".repeat(64));
    let mut bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&wrong), "");
    bytes.extend(format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", rig.host).bytes());
    let r = rig.exchange(&bytes).await;
    assert_eq!(r.status, 401);
    assert!(
        !r.text().contains("shell"),
        "the request behind a refusal was served"
    );
    // And a plain request with an upgrade-looking one behind it: only the first is answered.
    let mut bytes = format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", rig.host).into_bytes();
    let protocols = format!("papote.v1, token.{}", rig.session().await);
    bytes.extend(rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), ""));
    let r = rig.exchange(&bytes).await;
    assert_eq!(r.status, 200);
    let all = format!("{}{}", r.head, r.text());
    assert_eq!(all.matches("HTTP/1.1 ").count(), 1);
}
