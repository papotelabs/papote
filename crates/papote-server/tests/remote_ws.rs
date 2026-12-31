//! The server as a remote backend, end to end on 127.0.0.1: TLS with a certificate made by the
//! test, the shell's files, the session endpoint, the WebSocket opened with a session, and the
//! refusals (wrong key, wrong Host, wrong Origin, the rate limit).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common::{ORIGIN, TOKEN};
use crate::remote_ws_rig::{Setup, session_of, start, tls_setup};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn the_shell_is_served_over_tls_with_its_headers() {
    let r = start(tls_setup()).await;
    let (status, head, body) = r.get("/").await;
    assert_eq!(status, 200, "{head}");
    assert_eq!(body, "<html>shell</html>");
    let lower = head.to_lowercase();
    assert!(lower.contains("content-type: text/html; charset=utf-8"));
    assert!(lower.contains("strict-transport-security: max-age="));
    assert!(lower.contains("x-content-type-options: nosniff"));
    assert!(lower.contains("referrer-policy: no-referrer"));
    assert!(lower.contains("x-frame-options: deny"));
    assert!(lower.contains("frame-ancestors 'none'"));
    assert!(lower.contains(&format!("connect-src 'self' wss://{}", r.host)));
    assert!(!lower.contains("set-cookie"));
    let (status, head, body) = r.get("/w/default/c/1").await;
    assert_eq!(
        (status, body.as_str()),
        (200, "<html>shell</html>"),
        "{head}"
    );
    let (status, head, _) = r.get("/assets/app.js").await;
    assert!(status == 200 && head.contains("text/javascript"));
    assert_eq!(r.get("/assets/missing.js").await.0, 404);
    for hostile in ["/../x", "/%2e%2e/x", "/.env", "/a\\b", "/C:/x"] {
        assert_eq!(r.get(hostile).await.0, 400, "{hostile}");
    }
    let put = format!("PUT / HTTP/1.1\r\nHost: {}\r\n\r\n", r.host);
    assert_eq!(r.http(&put).await.0, 405);
    let wrong_host = "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n";
    assert_eq!(r.http(wrong_host).await.0, 403);
    let head_req = format!("HEAD / HTTP/1.1\r\nHost: {}\r\n\r\n", r.host);
    let (status, head, body) = r.http(&head_req).await;
    assert!(status == 200 && body.is_empty() && head.contains("Content-Length: 18"));
}

#[tokio::test]
async fn a_page_address_with_a_broken_escape_gets_the_shell_not_a_bad_request() {
    let r = start(tls_setup()).await;
    let (status, head, body) = r.get("/w/%E0%A4%A").await;
    assert_eq!(
        (status, body.as_str()),
        (200, "<html>shell</html>"),
        "{head}"
    );
    assert!(
        head.to_lowercase().contains("cache-control: no-cache"),
        "{head}"
    );
    assert_eq!(r.get("/assets/a%ZZ.js").await.0, 400);
}

#[tokio::test]
async fn a_session_signs_in_opens_the_socket_and_signs_out() {
    let r = start(tls_setup()).await;
    let (status, head, body) = r.sign_in(TOKEN).await;
    assert_eq!(status, 200, "{head}");
    assert!(
        !head.to_lowercase().contains("set-cookie"),
        "no cookie, ever"
    );
    let session = session_of(&body);

    let mut ws = r.open(&session).await;
    let listed = json!({ "jsonrpc": "2.0", "id": 2, "method": "workspace.list", "params": {} });
    ws.send(Message::Text(listed.to_string().into()))
        .await
        .unwrap();
    let Some(Ok(Message::Text(answer))) = ws.next().await else {
        panic!("no answer");
    };
    assert!(answer.as_str().contains("\"result\""));

    // The access key opens no socket in a remote backend (the desktop app trades it for a session
    // too), and a second session is another one.
    assert_eq!(r.ws_status(&r.host, &r.origin(), TOKEN).await, 401);
    assert_ne!(session_of(&r.sign_in(TOKEN).await.2), session);

    let bearer = format!("Authorization: Bearer {session}\r\n");
    let del = |extra: &str| {
        format!(
            "DELETE /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n{extra}\r\n",
            r.host,
            r.origin()
        )
    };
    assert_eq!(r.http(&del("")).await.0, 401, "no session");
    assert_eq!(r.http(&del(&bearer)).await.0, 204);
    assert_eq!(r.http(&del(&bearer)).await.0, 401, "already ended");
    assert_eq!(r.ws_status(&r.host, &r.origin(), &session).await, 401);
}

#[tokio::test]
async fn the_session_endpoint_checks_origin_type_size_and_key() {
    let r = start(tls_setup()).await;
    let ok = json!({ "key": TOKEN }).to_string();
    let json_type = "application/json";
    assert_eq!(
        r.post_session("https://evil.example", json_type, &ok, "")
            .await
            .0,
        403
    );
    assert_eq!(
        r.post_session("http://tauri.localhost", json_type, &ok, "")
            .await
            .0,
        403
    );
    let no_origin = format!(
        "POST /papote/session HTTP/1.1\r\nHost: {}\r\nContent-Type: {json_type}\r\nContent-Length: {}\r\n\r\n{ok}",
        r.host,
        ok.len()
    );
    assert_eq!(r.http(&no_origin).await.0, 403);
    assert_eq!(
        r.post_session(&r.origin(), "text/plain", &ok, "").await.0,
        415
    );
    assert_eq!(
        r.post_session(
            &r.origin(),
            "application/x-www-form-urlencoded",
            "key=x",
            ""
        )
        .await
        .0,
        415
    );
    let big = json!({ "key": "a".repeat(5000) }).to_string();
    assert_eq!(
        r.post_session(&r.origin(), json_type, &big, "").await.0,
        413
    );
    assert_eq!(
        r.post_session(&r.origin(), json_type, "not json", "")
            .await
            .0,
        400
    );
    assert_eq!(r.sign_in(&TOKEN.replace('0', "1")).await.0, 401);
    assert_eq!(r.sign_in("").await.0, 401);
    let (status, _, _) = r
        .post_session(&r.origin(), "application/json; charset=utf-8", &ok, "")
        .await;
    assert_eq!(status, 200);
    let get = format!("GET /papote/session HTTP/1.1\r\nHost: {}\r\n\r\n", r.host);
    // GET checks a session: a browser's fetch sends no Origin there, so none is let through (and
    // with no session to check it is a 401), while a wrong one is refused.
    assert_eq!(r.http(&get).await.0, 401);
    let foreign = get.replace("\r\n\r\n", "\r\nOrigin: https://evil.example\r\n\r\n");
    assert_eq!(r.http(&foreign).await.0, 403);
}

#[tokio::test]
async fn the_socket_is_refused_for_a_wrong_key_host_or_origin() {
    let r = start(tls_setup()).await;
    let (host, origin) = (r.host.clone(), r.origin());
    let session = session_of(&r.sign_in(TOKEN).await.2);
    assert_eq!(
        r.ws_status(&host, &origin, &TOKEN.replace('0', "1")).await,
        401
    );
    assert_eq!(
        r.ws_status(&host, &origin, TOKEN).await,
        401,
        "the access key is no socket credential here"
    );
    assert_eq!(
        r.ws_status(&host, &origin, &"ab".repeat(32)).await,
        401,
        "a session never made"
    );
    let other_host = format!("127.0.0.1:{}", r.port + 1);
    let statuses = [
        r.ws_status("evil.example", &origin, TOKEN).await,
        r.ws_status(&other_host, &origin, TOKEN).await,
        r.ws_status(&host, "https://evil.example", TOKEN).await,
        r.ws_status(&host, "http://127.0.0.1", TOKEN).await,
    ];
    assert_eq!(statuses, [403; 4]);
    let (_, head) = r.upgrade(&host, &origin, &session, "Cookie: a=b\r\n").await;
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    // The desktop app's origin is accepted with a session.
    let app_status = r.ws_status(&host, ORIGIN, &session).await;
    assert_eq!(app_status, 101);
    // A plain-text client of the TLS port is dropped, not served.
    let mut plain = TcpStream::connect(("127.0.0.1", r.port)).await.unwrap();
    plain
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    let mut buf = Vec::new();
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        plain.read_to_end(&mut buf),
    )
    .await;
    assert!(!String::from_utf8_lossy(&buf).contains("200 OK"));
}

#[tokio::test]
async fn too_many_failures_block_wrong_guesses_but_never_the_right_key_or_an_open_socket() {
    let r = start(tls_setup()).await;
    let first = session_of(&r.sign_in(TOKEN).await.2);
    let mut open = r.open(&first).await;
    for _ in 0..5 {
        assert_eq!(r.sign_in(&TOKEN.replace('0', "1")).await.0, 401);
    }
    // The address is blocked: a wrong guess is told so (429), a right key is not refused.
    let (status, head, _) = r.sign_in(&TOKEN.replace('0', "1")).await;
    assert_eq!(status, 429, "{head}");
    assert!(head.contains("Retry-After: "));
    let (status, head, body) = r.sign_in(TOKEN).await;
    assert_eq!(status, 200, "the right key while blocked: {head}");
    let session = session_of(&body);
    let by_key = r.ws_status(&r.host, &r.origin(), TOKEN).await;
    let by_session = r.ws_status(&r.host, &r.origin(), &session).await;
    assert_eq!(
        (by_key, by_session),
        (429, 101),
        "the key is no socket credential, a session passes"
    );
    assert_eq!(
        r.ws_status(&r.host, &r.origin(), &TOKEN.replace('0', "2"))
            .await,
        429,
        "a wrong one still counts and is told to wait"
    );
    let listed = json!({ "jsonrpc": "2.0", "id": 9, "method": "workspace.list", "params": {} });
    open.send(Message::Text(listed.to_string().into()))
        .await
        .unwrap();
    let Some(Ok(Message::Text(answer))) = open.next().await else {
        panic!("the open socket was cut");
    };
    assert!(answer.as_str().contains("\"result\""));
}

#[tokio::test]
async fn behind_a_proxy_the_forwarded_address_is_counted_only_from_a_trusted_peer() {
    let proxy = Setup {
        tls: false,
        serve_shell: false,
        public: Some("https://papote.example.com"),
        trusted: vec!["127.0.0.1".parse().unwrap()],
    };
    let r = start(proxy).await;
    assert_eq!(r.host, "papote.example.com");
    let wrong = TOKEN.replace('0', "1");
    let forwarded = |ip: &str| format!("X-Forwarded-For: forged, {ip}\r\n");
    let body = json!({ "key": wrong }).to_string();
    for _ in 0..5 {
        let (s, _, _) = r
            .post_session(
                &r.origin(),
                "application/json",
                &body,
                &forwarded("198.51.100.1"),
            )
            .await;
        assert_eq!(s, 401);
    }
    let blocked = r
        .post_session(
            &r.origin(),
            "application/json",
            &body,
            &forwarded("198.51.100.1"),
        )
        .await;
    assert_eq!(blocked.0, 429);
    let good = json!({ "key": TOKEN }).to_string();
    let other = r
        .post_session(
            &r.origin(),
            "application/json",
            &good,
            &forwarded("198.51.100.2"),
        )
        .await;
    assert_eq!(
        other.0, 200,
        "another client behind the proxy is not blocked"
    );
    // Plain HTTP behind a proxy: no shell, so 404, with HSTS; and the Host must be the public one.
    let (status, head, _) = r.get("/").await;
    assert_eq!(status, 404);
    assert!(head.to_lowercase().contains("strict-transport-security"));
    let local = "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    assert_eq!(r.http(local).await.0, 403);
}
