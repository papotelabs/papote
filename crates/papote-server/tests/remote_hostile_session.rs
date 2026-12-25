//! The session endpoint and the sign-out of the remote backend over the wire, attacked: the key in
//! every wrong shape, a session sent as a key, sign-out with the wrong credential, the sixteen-
//! session cap, a handshake header at the head's limit, guesses carried many to a handshake, and
//! a socket that outlives its session.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Rig, TAURI};
use papote_server::rate_limit::IP_FAILURES;
use papote_server::sessions::MAX_SESSIONS;
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn the_session_endpoint_takes_the_key_only_in_its_one_shape() {
    let rig = Rig::start(Opts::default()).await;
    let session = rig.session().await;
    let body = |key: &str| json!({ "key": key }).to_string();
    // A session is not a key; the key with other whitespace, case, length or a twin is not it.
    for key in [
        session.clone(),
        format!("{KEY} "),
        format!(" {KEY}"),
        format!("{KEY}\n"),
        KEY.to_uppercase(),
        KEY[..63].to_owned(),
        format!("{KEY}0"),
        "a".repeat(3000),
        String::new(),
        format!("{KEY}\u{0}"),
    ] {
        let r = rig.post_session(&body(&key), "").await;
        assert_eq!(r.status, 401, "{} bytes: {}", key.len(), r.head);
        assert!(!r.text().contains("\"session\""));
    }
    // Shapes of the JSON itself: never a success but the one right one.
    let right = KEY;
    for (name, text) in [
        (
            "twin keys",
            format!(r#"{{"key":"{right}","key":"{}"}}"#, "1".repeat(64)),
        ),
        ("number", r#"{"key":12345}"#.into()),
        ("null", r#"{"key":null}"#.into()),
        ("array", format!(r#"{{"key":["{right}"]}}"#)),
        ("object", format!(r#"{{"key":{{"k":"{right}"}}}}"#)),
        ("other name", format!(r#"{{"Key":"{right}"}}"#)),
        ("bare string", format!("\"{right}\"")),
        ("BOM", format!("\u{feff}{{\"key\":\"{right}\"}}")),
        ("trailing garbage", format!(r#"{{"key":"{right}"}} x"#)),
        ("empty", String::new()),
    ] {
        let r = rig.post_session(&text, "").await;
        assert!(
            r.status == 400 || r.status == 401,
            "{name}: {} {}",
            r.status,
            r.head
        );
        assert!(!r.text().contains("\"session\""), "{name} signed in");
    }
    // Extra fields beside the right key are ignored, and the content type is read strictly.
    let ok = r#"{"key":"KEY","admin":true}"#.replace("KEY", right);
    assert_eq!(rig.post_session(&ok, "").await.status, 200);
    let typed = |ct: &str| {
        let ok = body(right);
        format!(
            "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nX-Forwarded-For: 10.8.8.8\r\n\
             Content-Type: {ct}\r\nContent-Length: {}\r\n\r\n{ok}",
            rig.host,
            rig.origin(),
            ok.len()
        )
    };
    for (ct, want) in [
        ("application/json", 200),
        ("APPLICATION/JSON; charset=utf-8", 200),
        ("application/jsonx", 415),
        ("application/json5", 415),
        ("text/json", 415),
        ("application/x-www-form-urlencoded", 415),
        ("multipart/form-data; boundary=x", 415),
        ("", 415),
    ] {
        assert_eq!(
            rig.exchange(typed(ct).as_bytes()).await.status,
            want,
            "{ct:?}"
        );
    }
}

#[tokio::test]
async fn sign_out_wants_the_session_as_a_bearer_and_nothing_else() {
    let rig = Rig::start(Opts::default()).await;
    let a = rig.session().await;
    let b = rig.session().await;
    for auth in [
        None,
        Some(format!("Bearer {KEY}")),
        Some(format!("bearer {a}")),
        Some(format!("BEARER {a}")),
        Some(format!("Basic {a}")),
        Some(a.clone()),
        Some(format!("Bearer {}", &a[..63])),
        Some(format!("Bearer {a}0")),
        Some(format!("Bearer {}", a.to_uppercase())),
        Some("Bearer ".to_owned()),
        Some(format!("Bearer {a},{b}")),
    ] {
        let r = rig.delete_session(auth.as_deref()).await;
        assert_eq!(r.status, 401, "{auth:?}: {}", r.head);
    }
    assert_eq!(rig.ws_status(&a).await, 101, "none of them ended it");
    // Two Authorization headers, and a session in the query or a cookie, end nothing.
    let two = format!(
        "DELETE /papote/session?s={a} HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nX-Forwarded-For: 10.8.8.9\r\n\
         Authorization: Bearer {a}\r\nAuthorization: Bearer {a}\r\nCookie: session={a}\r\n\r\n",
        rig.host,
        rig.origin()
    );
    assert_eq!(rig.exchange(two.as_bytes()).await.status, 401);
    assert_eq!(rig.ws_status(&a).await, 101);
    // Foreign and desktop-app origins cannot sign out, whatever they hold.
    for origin in ["https://evil.example", TAURI] {
        let r = rig
            .request(
                "DELETE",
                "/papote/session",
                &format!("Origin: {origin}\r\nAuthorization: Bearer {a}\r\n"),
            )
            .await;
        assert_eq!(r.status, 403, "{origin}");
    }
    // The right bearer ends that one session only (spaces around the whole value are not part
    // of it; spaces inside are: they make another shape, refused above).
    assert_eq!(
        rig.delete_session(Some(&format!("Bearer  {a}")))
            .await
            .status,
        401
    );
    assert_eq!(
        rig.delete_session(Some(&format!("Bearer {a} ")))
            .await
            .status,
        204
    );
    assert_eq!(rig.ws_status(&a).await, 401);
    assert_eq!(rig.ws_status(&b).await, 101);
}

#[tokio::test]
async fn the_seventeenth_session_signs_the_first_out_over_the_wire() {
    let rig = Rig::start(Opts::default()).await;
    let mut all = Vec::new();
    for _ in 0..MAX_SESSIONS + 1 {
        all.push(rig.session().await);
    }
    assert_eq!(rig.ws_status(&all[0]).await, 401);
    assert_eq!(
        rig.delete_session(Some(&format!("Bearer {}", all[0])))
            .await
            .status,
        401
    );
    for s in &all[1..] {
        assert_eq!(rig.ws_status(s).await, 101);
    }
}

#[tokio::test]
async fn a_handshake_with_a_header_near_the_limit_is_judged_and_a_bigger_one_never_opens() {
    let rig = Rig::start(Opts::default()).await;
    let origin = rig.origin();
    // 200 wrong entries and the key last: as long as the head allows, and refused unread (a
    // handshake carries at most two `token.*` entries).
    let mut entries: Vec<String> = (0..200).map(|i| format!("token.{i:064x}")).collect();
    entries.push(format!("token.{KEY}"));
    let protocols = format!("papote.v1, {}", entries.join(", "));
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), "");
    assert!(bytes.len() < 16 * 1024);
    assert_eq!(rig.handshake(&bytes).await.0.status, 401);
    // A header over the head limit is refused (or cut), never opened.
    let big = format!("papote.v1, token.{KEY}, {}", "token.a, ".repeat(3000));
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&big), "");
    assert!(bytes.len() > 16 * 1024);
    let status = rig.handshake(&bytes).await.0.status;
    assert!(status == 431 || status == 0, "{status}");
}

/// A handshake with more than two `token.*` entries is refused unread and counts as ONE failure of
/// its address, never in the global total: a crafted request is not a guess, and must not be a
/// cheap way to lock the person out (or to start the block that slows everyone).
#[tokio::test]
async fn a_handshake_with_many_token_entries_is_one_failure_of_its_address_only() {
    let rig = Rig::start(Opts::untrusted()).await;
    let origin = rig.origin();
    let crafted = |n: usize| {
        let entries: Vec<String> = (0..n).map(|i| format!("token.{i:064x}")).collect();
        let protocols = format!("papote.v1, {}", entries.join(", "));
        rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), "")
    };
    // Four such handshakes, however many entries, are four failures: the fifth failure of any
    // kind starts the block, so the next wrong one is told to wait.
    for n in [3, 10, 200, 3] {
        assert_eq!(
            rig.handshake(&crafted(n)).await.0.status,
            401,
            "{n} entries"
        );
    }
    let wrong = format!("papote.v1, token.{}", "2".repeat(64));
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&wrong), "");
    assert_eq!(
        rig.handshake(&bytes).await.0.status,
        401,
        "the fifth failure"
    );
    assert_eq!(
        rig.handshake(&bytes).await.0.status,
        429,
        "a wrong one waits"
    );
    assert_eq!(
        rig.ws_status_signed_in().await,
        101,
        "a session made with the right key is never blocked"
    );
}

#[tokio::test]
async fn crafted_handshakes_from_many_addresses_never_start_the_global_block() {
    use papote_server::rate_limit::GLOBAL_FAILURES;
    let rig = Rig::start(Opts::default()).await;
    let origin = rig.origin();
    let entries: Vec<String> = (0..3).map(|i| format!("token.{i:064x}")).collect();
    let protocols = format!("papote.v1, {}", entries.join(", "));
    for _ in 0..GLOBAL_FAILURES + 5 {
        // Each from an address of its own (the rig trusts 127.0.0.1 as a proxy).
        let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), "");
        assert_eq!(rig.handshake(&bytes).await.0.status, 401);
    }
    // A wrong key from a new address is an ordinary 401, not the global block's 429.
    let wrong = format!("papote.v1, token.{}", "2".repeat(64));
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&wrong), "");
    assert_eq!(rig.handshake(&bytes).await.0.status, 401);
}

/// Signing out is meant to end what the session could do. A socket opened with the session
/// stays open after the sign-out (and past the twelve hours).
#[tokio::test]
async fn a_socket_opened_with_a_session_is_closed_when_the_session_is_signed_out() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::WebSocketStream;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::protocol::Role;
    let rig = Rig::start(Opts::default()).await;
    let session = rig.session().await;
    let origin = rig.origin();
    let bytes = rig.upgrade_bytes(
        Some(&rig.host),
        Some(&origin),
        Some(&format!("papote.v1, token.{session}")),
        "",
    );
    let (reply, stream) = rig.handshake(&bytes).await;
    assert_eq!(reply.status, 101);
    let mut ws = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "hello", "params": { "api": 1 } });
    ws.send(Message::Text(hello.to_string().into()))
        .await
        .unwrap();
    assert!(ws.next().await.is_some());
    assert_eq!(
        rig.delete_session(Some(&format!("Bearer {session}")))
            .await
            .status,
        204
    );
    let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "workspace.list", "params": {} });
    let sent = ws.send(Message::Text(list.to_string().into())).await;
    let answer = tokio::time::timeout(Duration::from_secs(5), ws.next()).await;
    let alive = sent.is_ok() && matches!(answer, Ok(Some(Ok(Message::Text(_)))));
    assert!(!alive, "the signed-out session still drives a socket");
}

/// `GET /papote/session` tells a browser whether its session is still live.
#[tokio::test]
async fn get_session_says_how_long_a_live_session_has_left() {
    let rig = Rig::start(Opts::default()).await;
    let session = rig.session().await;
    let origin = rig.origin();
    let get = |auth: Option<String>, origin: String, ip: &str| {
        let auth = auth
            .map(|a| format!("Authorization: {a}\r\n"))
            .unwrap_or_default();
        format!(
            "GET /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {origin}\r\n\
             X-Forwarded-For: {ip}\r\n{auth}\r\n",
            rig.host
        )
    };
    let ok = rig
        .exchange(
            get(
                Some(format!("Bearer {session}")),
                origin.clone(),
                "10.9.0.1",
            )
            .as_bytes(),
        )
        .await;
    assert_eq!(ok.status, 200, "{}", ok.head);
    let left = serde_json::from_slice::<serde_json::Value>(&ok.body).unwrap()["expiresIn"]
        .as_u64()
        .unwrap();
    assert!(left > 0 && left <= 12 * 60 * 60, "{left}");
    assert!(
        ok.header("Content-Security-Policy").is_some(),
        "{}",
        ok.head
    );
    assert!(ok.header("Access-Control-Allow-Origin").is_none());
    // No bearer, the key as a bearer, another origin: refused, and no session is read.
    let keyed = Some(format!("Bearer {KEY}"));
    for (auth, from, want) in [
        (None, origin.clone(), 401),
        (keyed, origin.clone(), 401),
        (
            Some(format!("Bearer {session}")),
            "https://evil.example".to_owned(),
            403,
        ),
    ] {
        let r = rig.exchange(get(auth, from, "10.9.0.2").as_bytes()).await;
        assert_eq!(r.status, want, "{}", r.head);
        assert!(!r.text().contains("expiresIn"));
    }
    // A wrong session sent as a well-formed bearer counts as a failed sign-in: past five, a wrong
    // one is told to wait, and the right one is still answered (never locked out).
    let wrong = Some(format!("Bearer {}", "1".repeat(64)));
    for _ in 0..5 {
        let r = rig
            .exchange(get(wrong.clone(), origin.clone(), "10.9.0.3").as_bytes())
            .await;
        assert_eq!(r.status, 401);
    }
    let blocked = get(wrong, origin.clone(), "10.9.0.3");
    assert_eq!(rig.exchange(blocked.as_bytes()).await.status, 429);
    let right = get(
        Some(format!("Bearer {session}")),
        origin.clone(),
        "10.9.0.3",
    );
    assert_eq!(rig.exchange(right.as_bytes()).await.status, 200);
    // Signed out, the session is not live any more.
    assert_eq!(
        rig.delete_session(Some(&format!("Bearer {session}")))
            .await
            .status,
        204
    );
    let after = get(Some(format!("Bearer {session}")), origin, "10.9.0.4");
    assert_eq!(rig.exchange(after.as_bytes()).await.status, 401);
}

/// A same-origin `fetch()` GET carries no `Origin` (the Fetch spec): the shell's probe is
/// answered, and learns that a session is dead.
#[tokio::test]
async fn get_session_without_an_origin_is_answered_like_a_browsers_fetch() {
    let rig = Rig::start(Opts::default()).await;
    let session = rig.session().await;
    let get = |auth: &str, origin: Option<&str>, ip: &str| {
        let origin = origin
            .map(|o| format!("Origin: {o}\r\n"))
            .unwrap_or_default();
        format!(
            "GET /papote/session HTTP/1.1\r\nHost: {}\r\n{origin}X-Forwarded-For: {ip}\r\n\
             Authorization: Bearer {auth}\r\n\r\n",
            rig.host
        )
    };
    let live = rig
        .exchange(get(&session, None, "10.9.1.1").as_bytes())
        .await;
    assert_eq!(live.status, 200, "{}", live.head);
    assert!(live.text().contains("expiresIn"));
    let dead = "1".repeat(64);
    let r = rig.exchange(get(&dead, None, "10.9.1.2").as_bytes()).await;
    assert_eq!(r.status, 401, "{}", r.head);
    // A wrong Origin is still refused, however right the session; so is a repeated one.
    let r = rig
        .exchange(get(&session, Some("https://evil.example"), "10.9.1.3").as_bytes())
        .await;
    assert_eq!(r.status, 403, "{}", r.head);
    assert!(!r.text().contains("expiresIn"));
    let twice = format!("Origin: {}\r\n", rig.origin());
    let both = get(&session, Some(&rig.origin()), "10.9.1.4")
        .replace("\r\n\r\n", &format!("\r\n{twice}\r\n"));
    assert_eq!(rig.exchange(both.as_bytes()).await.status, 403);
    // The Origin stays required where a browser always sends it.
    let post = format!(
        "POST /papote/session HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
         X-Forwarded-For: 10.9.1.5\r\nContent-Length: 2\r\n\r\n{{}}",
        rig.host
    );
    assert_eq!(rig.exchange(post.as_bytes()).await.status, 403);
    let delete = format!(
        "DELETE /papote/session HTTP/1.1\r\nHost: {}\r\nX-Forwarded-For: 10.9.1.6\r\n\
         Authorization: Bearer {session}\r\n\r\n",
        rig.host
    );
    assert_eq!(rig.exchange(delete.as_bytes()).await.status, 403);
    // So the refused DELETE did not end the session.
    let still = rig
        .exchange(get(&session, None, "10.9.1.7").as_bytes())
        .await;
    assert_eq!(still.status, 200, "{}", still.head);
}

/// A dead probe is a failed credential, as it has to be (it is a guess at a session); a sign-out
/// of a session that is already gone is not: the shell signs out with whatever it kept.
#[tokio::test]
async fn signing_out_a_session_that_is_gone_counts_no_failure() {
    let rig = Rig::start(Opts::default()).await;
    let session = rig.session().await;
    let delete = |auth: &str| {
        format!(
            "DELETE /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n\
             X-Forwarded-For: 10.9.2.1\r\nAuthorization: Bearer {auth}\r\n\r\n",
            rig.host,
            rig.origin()
        )
    };
    assert_eq!(rig.exchange(delete(&session).as_bytes()).await.status, 204);
    // Gone now (the same case as an expired one), and one that never was: answered as before,
    // far more often than the five failures that block an address.
    let never = "2".repeat(64);
    for text in [session.as_str(), never.as_str()] {
        for _ in 0..IP_FAILURES * 2 {
            let r = rig.exchange(delete(text).as_bytes()).await;
            assert_eq!(r.status, 401, "{}", r.head);
        }
    }
    // The address is not blocked: it was never counted.
    let probe = format!(
        "GET /papote/session HTTP/1.1\r\nHost: {}\r\nX-Forwarded-For: 10.9.2.1\r\n\
         Authorization: Bearer {never}\r\n\r\n",
        rig.host
    );
    for _ in 0..IP_FAILURES {
        assert_eq!(rig.exchange(probe.as_bytes()).await.status, 401);
    }
    assert_eq!(rig.exchange(probe.as_bytes()).await.status, 429);
}
