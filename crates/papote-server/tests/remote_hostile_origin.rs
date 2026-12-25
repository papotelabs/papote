//! `Host` and `Origin` of the remote backend, hit with every spelling a hostile page or program
//! can send (DNS rebinding, a foreign page, an other-cased or other-ported origin), on the plain
//! pages, the WebSocket and the session endpoint; and the headers every answer carries.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Rig, TAURI, ws_key};

const PUBLIC: &str = "https://papote.example.com:8443";
const HOST: &str = "papote.example.com:8443";

fn named(public: &'static str) -> Opts {
    Opts {
        public: Some(public),
        ..Opts::default()
    }
}

/// The status of a handshake with a session of its own and `Origin` lines `origins`.
async fn ws_origins(rig: &Rig, origins: &[&str]) -> u16 {
    let protocols = format!("papote.v1, token.{}", rig.session().await);
    let extra: String = origins.iter().map(|o| format!("Origin: {o}\r\n")).collect();
    let bytes = rig.upgrade_bytes(Some(HOST), None, Some(&protocols), &extra);
    rig.handshake(&bytes).await.0.status
}

/// A sign-in with the right key and `Origin` lines `origins` (the rig adds none of its own).
async fn sign_in_from(rig: &Rig, origins: &[&str]) -> crate::remote_harness::Reply {
    let body = serde_json::json!({ "key": KEY }).to_string();
    let lines: String = origins.iter().map(|o| format!("Origin: {o}\r\n")).collect();
    let req = format!(
        "POST /papote/session HTTP/1.1\r\nHost: {HOST}\r\nX-Forwarded-For: {}\r\n{lines}\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        rig.fresh_ip(),
        body.len()
    );
    rig.exchange(req.as_bytes()).await
}

/// A GET of `/` with exactly the header lines given (no `Host` added).
async fn get_with(rig: &Rig, lines: &str) -> u16 {
    let req = format!("GET / HTTP/1.1\r\n{lines}\r\n");
    rig.exchange(req.as_bytes()).await.status
}

#[tokio::test]
async fn only_the_public_host_is_served() {
    let rig = Rig::start(named(PUBLIC)).await;
    assert_eq!(rig.host, HOST);
    for (lines, want) in [
        (format!("Host: {HOST}\r\n"), 200),
        (format!("Host: {}\r\n", HOST.to_uppercase()), 200),
        (format!("Host:   {HOST}  \r\n"), 200),
        (String::new(), 403),
        (format!("Host: {HOST}\r\nHost: {HOST}\r\n"), 403),
        (format!("Host: {HOST}\r\nHost: evil.example\r\n"), 403),
        (format!("Host: evil.example\r\nHost: {HOST}\r\n"), 403),
        (format!("Host: {HOST}.\r\n"), 403),
        (format!("Host: {HOST}:1\r\n"), 403),
        (format!("Host: {HOST}\t.evil.example\r\n"), 403),
        ("Host: papote.example.com\r\n".into(), 403),
        ("Host: papote.example.com:443\r\n".into(), 403),
        ("Host: papote.example.com:8444\r\n".into(), 403),
        (format!("Host: user@{HOST}\r\n"), 403),
        (format!("Host: {HOST}@evil.example\r\n"), 403),
        (format!("Host: evil.example/{HOST}\r\n"), 403),
        (format!("Host: {HOST}%00\r\n"), 403),
        ("Host: papote.example.com%3a8443\r\n".into(), 403),
        ("Host: 127.0.0.1\r\n".into(), 403),
        (format!("Host: 127.0.0.1:{}\r\n", rig.port), 403),
        (format!("Host: localhost:{}\r\n", rig.port), 403),
        ("Host: \r\n".into(), 403),
        (format!("X-Host: {HOST}\r\n"), 403),
        (format!("X-Forwarded-Host: {HOST}\r\n"), 403),
        (format!("Forwarded: host={HOST}\r\n"), 403),
    ] {
        assert_eq!(get_with(&rig, &lines).await, want, "{lines:?}");
    }
    // HTTP/1.0 without a Host is refused as well.
    assert_eq!(rig.exchange(b"GET / HTTP/1.0\r\n\r\n").await.status, 403);
}

#[tokio::test]
async fn an_ipv6_public_origin_is_matched_by_its_canonical_spelling_only() {
    let rig = Rig::start(named("https://[::1]:8443")).await;
    assert_eq!(rig.host, "[::1]:8443");
    for (host, want) in [
        ("[::1]:8443", 200),
        ("[::1]", 403),
        ("[0:0:0:0:0:0:0:1]:8443", 403),
        ("[::1]:8443]", 403),
        ("::1:8443", 403),
        ("[::ffff:127.0.0.1]:8443", 403),
        ("[::2]:8443", 403),
        ("127.0.0.1:8443", 403),
    ] {
        assert_eq!(
            get_with(&rig, &format!("Host: {host}\r\n")).await,
            want,
            "{host}"
        );
    }
}

#[tokio::test]
async fn the_socket_takes_the_public_and_the_tauri_origins_only() {
    let rig = Rig::start(named(PUBLIC)).await;
    for ok in [PUBLIC, TAURI, "tauri://localhost"] {
        assert_eq!(ws_origins(&rig, &[ok]).await, 101, "{ok}");
    }
    for bad in [
        "null",
        "",
        " ",
        "https://papote.example.com:8443/",
        "https://papote.example.com",
        "https://papote.example.com:443",
        "https://papote.example.com:8444",
        "http://papote.example.com:8443",
        "HTTPS://PAPOTE.EXAMPLE.COM:8443",
        "https://Papote.example.com:8443",
        "https://papote.example.com:8443.evil.example",
        "https://papote.example.com:8443@evil.example",
        "https://evil.example@papote.example.com:8443",
        "https://evil.example",
        "https://papote.example.com.:8443",
        "https://papote.example.com:8443 https://evil.example",
        "https://papote.example.com:8443, https://evil.example",
        "https://papote.example.com:8443#x",
        "file://",
        "http://localhost:1420",
        "tauri://localhost/",
        "tauri://localhost:80",
        "https://tauri.localhost",
        "http://tauri.localhost.evil.example",
        "chrome-extension://abc",
    ] {
        assert_eq!(ws_origins(&rig, &[bad]).await, 403, "{bad:?}");
    }
    // No Origin at all, or two of them (even two right ones): refused.
    assert_eq!(ws_origins(&rig, &[]).await, 403);
    assert_eq!(ws_origins(&rig, &[PUBLIC, PUBLIC]).await, 403);
    assert_eq!(
        ws_origins(&rig, &[PUBLIC, "https://evil.example"]).await,
        403
    );
    // A refused Host or Origin is no failed sign-in: the owner is not locked out by them.
    assert_eq!(rig.ws_status_signed_in().await, 101);
}

#[tokio::test]
async fn the_protocol_header_may_come_in_several_lines() {
    let rig = Rig::start(named(PUBLIC)).await;
    let session = rig.session().await;
    let extra = format!("Sec-WebSocket-Protocol: token.{session}\r\n");
    let bytes = rig.upgrade_bytes(Some(HOST), Some(PUBLIC), Some("papote.v1"), &extra);
    assert_eq!(rig.handshake(&bytes).await.0.status, 101);
    // Without Sec-WebSocket-Key the handshake is a 400 whatever the credential, never a 101.
    let bytes = String::from_utf8(rig.upgrade_bytes(
        Some(HOST),
        Some(PUBLIC),
        Some(&format!("papote.v1, token.{session}")),
        "",
    ))
    .unwrap()
    .replace(&format!("Sec-WebSocket-Key: {}\r\n", ws_key()), "");
    let r = rig.handshake(bytes.as_bytes()).await.0;
    assert!(r.status == 400 || r.status == 0, "{}", r.head);
    assert_eq!(rig.ws_status(&session).await, 101, "the server went on");
}

#[tokio::test]
async fn the_session_endpoint_takes_the_exact_page_origin_only() {
    let rig = Rig::start(named(PUBLIC)).await;
    for bad in [
        "null",
        "https://evil.example",
        "https://papote.example.com:8443/",
        "https://papote.example.com",
        "http://papote.example.com:8443",
        "HTTPS://PAPOTE.EXAMPLE.COM:8443",
        "https://papote.example.com:8443.evil.example",
        TAURI,
        "tauri://localhost",
        "",
    ] {
        let r = sign_in_from(&rig, &[bad]).await;
        assert_eq!(r.status, 403, "{bad:?}: {}", r.head);
        assert!(!r.text().contains("session"), "{bad:?} signed in");
        assert!(r.header("Access-Control-Allow-Origin").is_none());
    }
    assert_eq!(sign_in_from(&rig, &[]).await.status, 403, "no Origin");
    assert_eq!(
        sign_in_from(&rig, &[PUBLIC, PUBLIC]).await.status,
        403,
        "two Origins"
    );
    assert_eq!(
        sign_in_from(&rig, &["https://evil.example", PUBLIC])
            .await
            .status,
        403
    );
    // The right key from a foreign page is never even compared: no failure was counted, so the
    // owner signs in at once.
    assert_eq!(sign_in_from(&rig, &[PUBLIC]).await.status, 200);
}

#[tokio::test]
async fn every_answer_carries_the_security_headers_and_no_credential() {
    let rig = Rig::start(named(PUBLIC)).await;
    let no_shell = Rig::start(Opts {
        serve_shell: false,
        ..named(PUBLIC)
    })
    .await;
    // Exactly the head limit, never ended: answered 431 before anything is left unread.
    let start = format!("GET / HTTP/1.1\r\nHost: {HOST}\r\nX: ");
    let long = format!("{start}{}", "a".repeat(16 * 1024 - start.len()));
    let wrong = serde_json::json!({ "key": "0".repeat(64) }).to_string();
    let mut replies = vec![
        rig.get("/").await,
        rig.get("/assets/app.js").await,
        rig.get("/nothing.png").await,
        rig.get("/../x").await,
        rig.request("PUT", "/", "").await,
        rig.request("GET", "/papote/session", "").await,
        rig.exchange(b"GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n")
            .await,
        rig.exchange(b"garbage\r\n\r\n").await,
        rig.exchange(long.as_bytes()).await,
        rig.post_session(&wrong, "").await,
        rig.post_session("not json", "").await,
        rig.delete_session(None).await,
        no_shell.get("/").await,
        no_shell.get("/papote/session").await,
    ];
    let signed = rig.sign_in(KEY).await;
    assert_eq!(signed.status, 200);
    replies.push(signed);
    for (i, r) in replies.iter().enumerate() {
        let lower = r.head.to_lowercase();
        assert_ne!(r.status, 0, "answer {i} is empty");
        for must in [
            "x-content-type-options: nosniff",
            "referrer-policy: no-referrer",
            "x-frame-options: deny",
            "content-security-policy: ",
            "strict-transport-security: ",
            "connection: close",
            "cross-origin-opener-policy: same-origin",
        ] {
            assert!(
                lower.contains(must),
                "answer {i} ({}) lacks {must}",
                r.status
            );
        }
        assert!(lower.contains("frame-ancestors 'none'"), "answer {i}");
        assert!(
            lower.contains("connect-src 'self' wss://papote.example.com:8443"),
            "answer {i}"
        );
        for never in [
            "set-cookie",
            "access-control-",
            "server:",
            "x-powered-by",
            "www-authenticate",
        ] {
            assert!(
                !lower.contains(never),
                "answer {i} ({}) has {never}",
                r.status
            );
        }
        let length: usize = r.header("Content-Length").unwrap().parse().unwrap();
        assert_eq!(length, r.body.len(), "answer {i}");
    }
}
