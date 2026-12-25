//! How a session of the remote backend ends, end to end: `DELETE /papote/sessions` (every one,
//! their sockets closed), the idle limit (read on a clock the test moves), and the access key
//! that opens no socket here (a client trades it for a session at `POST /papote/session`).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Reply, Rig, Stream, TAURI};
use futures_util::{SinkExt, StreamExt};
use papote_server::sessions::{NowFn, SESSION_IDLE};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

type Ws = WebSocketStream<Stream>;

/// A clock the test moves, and the way to move it.
fn clock() -> (NowFn, impl Fn(Duration)) {
    let base = Instant::now();
    let ms = Arc::new(AtomicU64::new(0));
    let read = ms.clone();
    let now: NowFn = Arc::new(move || base + Duration::from_millis(read.load(Ordering::SeqCst)));
    (now, move |by: Duration| {
        ms.fetch_add(by.as_millis() as u64, Ordering::SeqCst);
    })
}

/// A socket opened with `session`.
async fn open(rig: &Rig, session: &str) -> Ws {
    let protocols = format!("papote.v1, token.{session}");
    let origin = rig.origin();
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), "");
    let (reply, stream) = rig.handshake(&bytes).await;
    assert_eq!(reply.status, 101, "{}", reply.head);
    WebSocketStream::from_raw_socket(stream, Role::Client, None).await
}

/// Whether the socket answers a `hello`.
async fn answers(ws: &mut Ws) -> bool {
    let hello = json!({ "jsonrpc": "2.0", "id": 7, "method": "hello", "params": { "api": 1 } });
    if ws
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return false;
    }
    let next = tokio::time::timeout(Duration::from_secs(5), ws.next()).await;
    let Ok(Some(Ok(Message::Text(text)))) = next else {
        return false;
    };
    serde_json::from_str::<Value>(text.as_str()).is_ok_and(|v| v["result"]["api"] == 1)
}

/// Whether the server closes the socket (a close frame or the end of the stream) within a few
/// seconds.
async fn is_closed(ws: &mut Ws) -> bool {
    let ended = async {
        loop {
            match ws.next().await {
                None | Some(Err(_) | Ok(Message::Close(_))) => return,
                Some(Ok(_)) => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), ended)
        .await
        .is_ok()
}

async fn delete_all(rig: &Rig, authorization: Option<&str>, origin: Option<&str>) -> Reply {
    let mut extra = String::new();
    if let Some(o) = origin {
        extra += &format!("Origin: {o}\r\n");
    }
    if let Some(a) = authorization {
        extra += &format!("Authorization: {a}\r\n");
    }
    rig.request("DELETE", "/papote/sessions", &extra).await
}

async fn probe(rig: &Rig, session: &str) -> u16 {
    let auth = format!("Authorization: Bearer {session}\r\n");
    rig.request("GET", "/papote/session", &auth).await.status
}

#[tokio::test]
async fn signing_out_everywhere_ends_every_session_and_closes_their_sockets() {
    let rig = Rig::start(Opts::default()).await;
    let (a, b) = (rig.session().await, rig.session().await);
    let (mut wa, mut wb) = (open(&rig, &a).await, open(&rig, &b).await);
    assert!(answers(&mut wa).await && answers(&mut wb).await);
    let origin = rig.origin();
    let r = delete_all(&rig, Some(&format!("Bearer {a}")), Some(&origin)).await;
    assert_eq!(r.status, 204, "{}", r.head);
    assert!(r.body.is_empty());
    // The session that asked, and the other one, are gone with their sockets.
    assert!(
        is_closed(&mut wa).await,
        "the socket of the session that asked stayed open"
    );
    assert!(
        is_closed(&mut wb).await,
        "the socket of the other session stayed open"
    );
    for s in [&a, &b] {
        assert_eq!(probe(&rig, s).await, 401);
        assert_eq!(rig.ws_status(s).await, 401);
    }
    // Signing in again works as ever.
    assert_eq!(rig.ws_status_signed_in().await, 101);
}

#[tokio::test]
async fn signing_out_everywhere_has_the_rules_of_signing_out_one_session() {
    // One address for every request, so a count would show.
    let rig = Rig::start(Opts::untrusted()).await;
    let session = rig.session().await;
    let other = rig.session().await;
    let origin = rig.origin();
    let bearer = format!("Bearer {session}");
    // Only DELETE, and only from the page's own origin on the right Host.
    let wrong_method = rig.request("GET", "/papote/sessions", "").await;
    assert_eq!(wrong_method.status, 405, "{}", wrong_method.head);
    assert_eq!(wrong_method.header("Allow").as_deref(), Some("DELETE"));
    for bad in [
        None,
        Some("https://evil.example"),
        Some(TAURI),
        Some("null"),
    ] {
        let r = delete_all(&rig, Some(&bearer), bad).await;
        assert_eq!(r.status, 403, "{bad:?}: {}", r.head);
    }
    let evil_host = format!(
        "DELETE /papote/sessions HTTP/1.1\r\nHost: evil.example\r\nOrigin: {origin}\r\n\
         Authorization: {bearer}\r\n\r\n"
    );
    assert_eq!(rig.exchange(evil_host.as_bytes()).await.status, 403);
    // No session, or a dead one, is a 401 that counts for nothing: more than the five that
    // would block an address leave it open.
    let dead = format!("Bearer {}", "1".repeat(64));
    for _ in 0..12 {
        for authorization in [None, Some("Bearer nope"), Some(dead.as_str())] {
            let r = delete_all(&rig, authorization, Some(&origin)).await;
            assert_eq!(r.status, 401, "{authorization:?}: {}", r.head);
        }
    }
    assert_eq!(
        rig.sign_in(&"1".repeat(64)).await.status,
        401,
        "not blocked"
    );
    // None of it ended anything.
    assert_eq!(probe(&rig, &session).await, 200);
    assert_eq!(probe(&rig, &other).await, 200);
    // A session signed out on its own cannot sign the others out.
    assert_eq!(rig.delete_session(Some(&bearer)).await.status, 204);
    assert_eq!(
        delete_all(&rig, Some(&bearer), Some(&origin)).await.status,
        401
    );
    assert_eq!(probe(&rig, &other).await, 200);
}

#[tokio::test]
async fn a_session_with_no_socket_and_no_probe_ends_after_four_hours() {
    let (now, advance) = clock();
    let rig = Rig::start(Opts {
        clock: Some(now),
        ..Opts::default()
    })
    .await;
    let step = SESSION_IDLE - Duration::from_secs(1);
    // A probe keeps a session alive, though not past its twelve hours.
    let probed = rig.session().await;
    advance(step);
    assert_eq!(probe(&rig, &probed).await, 200);
    advance(step);
    assert_eq!(probe(&rig, &probed).await, 200, "the probe kept it");
    advance(SESSION_IDLE);
    assert_eq!(probe(&rig, &probed).await, 401, "four hours with no use");
    assert_eq!(rig.ws_status(&probed).await, 401);
    // An open socket keeps one alive as long as it is open.
    let held = rig.session().await;
    let mut ws = open(&rig, &held).await;
    advance(SESSION_IDLE + SESSION_IDLE);
    assert!(answers(&mut ws).await, "the socket was cut");
    assert_eq!(probe(&rig, &held).await, 200);
    // One never used ends just the same, and its socket cannot open.
    let unused = rig.session().await;
    advance(SESSION_IDLE);
    assert_eq!(rig.ws_status(&unused).await, 401);
}

#[tokio::test]
async fn the_access_key_opens_no_socket_and_a_non_browser_client_signs_in_with_the_origin() {
    let rig = Rig::start(Opts::untrusted()).await;
    // The key in `Sec-WebSocket-Protocol` is a wrong credential, counted: the fifth is the
    // failure that starts the block, the sixth is told to wait.
    for n in 1..=5 {
        assert_eq!(rig.ws_status(KEY).await, 401, "key on a socket, {n}");
    }
    assert_eq!(rig.ws_status(KEY).await, 429);
    // The program that trades its key for a session sends the origin itself and nothing of a
    // browser: no Sec-Fetch-*, no cookie; a User-Agent or none, whatever the type's parameters.
    let body = json!({ "key": KEY }).to_string();
    for (media, extra) in [
        ("application/json", ""),
        (
            "application/json",
            "User-Agent: papote-app/1.0\r\nAccept: */*\r\n",
        ),
        ("application/json; charset=utf-8", ""),
    ] {
        let req = format!(
            "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n{extra}\
             Content-Type: {media}\r\nContent-Length: {}\r\n\r\n{body}",
            rig.host,
            rig.origin(),
            body.len()
        );
        // Blocked as the address is, the right key still gets its session.
        let r = rig.exchange(req.as_bytes()).await;
        assert_eq!(r.status, 200, "{}", r.head);
        assert_eq!(rig.ws_status(&r.session()).await, 101);
    }
}
