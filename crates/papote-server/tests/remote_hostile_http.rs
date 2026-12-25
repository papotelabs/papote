//! The HTTP front of the remote backend, hit with what a hostile peer on the network sends:
//! smuggling shapes, malformed and oversized heads, other protocols, other methods and pipelining.
//! Slow clients are `remote_hostile_slow`'s.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{KEY, Opts, Rig};
use serde_json::json;

fn signed_in_body() -> String {
    json!({ "key": KEY }).to_string()
}

/// A sign-in POST with the given header lines (no `Content-Length` unless `extra` has it).
fn post(rig: &Rig, extra: &str, body: &str) -> Vec<u8> {
    format!(
        "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n\
         Content-Type: application/json\r\n{extra}\r\n{body}",
        rig.host,
        rig.origin()
    )
    .into_bytes()
}

#[tokio::test]
async fn smuggling_shapes_are_refused_and_never_sign_in() {
    let rig = Rig::start(Opts::default()).await;
    let body = signed_in_body();
    let n = body.len();
    let chunked = format!("{:x}\r\n{body}\r\n0\r\n\r\n", n);
    let cases: Vec<(&str, String, u16)> = vec![
        (
            "CL and TE",
            format!("Content-Length: {n}\r\nTransfer-Encoding: chunked\r\n"),
            400,
        ),
        (
            "TE and CL",
            format!("Transfer-Encoding: chunked\r\nContent-Length: {n}\r\n"),
            400,
        ),
        ("TE alone", "Transfer-Encoding: chunked\r\n".into(), 400),
        (
            "TE identity",
            format!("Transfer-Encoding: identity\r\nContent-Length: {n}\r\n"),
            400,
        ),
        (
            "TE lower case",
            format!("transfer-encoding: chunked\r\nContent-Length: {n}\r\n"),
            400,
        ),
        (
            "TE space before colon",
            format!("Transfer-Encoding : chunked\r\nContent-Length: {n}\r\n"),
            400,
        ),
        (
            "TE tab value",
            format!("Transfer-Encoding:\tchunked\r\nContent-Length: {n}\r\n"),
            400,
        ),
        (
            "two equal CL",
            format!("Content-Length: {n}\r\nContent-Length: {n}\r\n"),
            400,
        ),
        (
            "two different CL",
            format!("Content-Length: {n}\r\nContent-Length: 0\r\n"),
            400,
        ),
        ("CL list", format!("Content-Length: {n}, {n}\r\n"), 400),
        ("CL signed", format!("Content-Length: +{n}\r\n"), 400),
        ("CL negative", "Content-Length: -1\r\n".into(), 400),
        ("CL hex", "Content-Length: 0x10\r\n".into(), 400),
        ("CL inner space", "Content-Length: 1 2\r\n".into(), 400),
        ("CL empty", "Content-Length: \r\n".into(), 400),
        (
            "CL huge",
            "Content-Length: 99999999999999999999\r\n".into(),
            413,
        ),
        ("CL over the limit", "Content-Length: 4097\r\n".into(), 413),
        ("no CL", String::new(), 411),
    ];
    for (name, extra, want) in cases {
        let sent = if name.starts_with("TE alone") {
            chunked.clone()
        } else {
            body.clone()
        };
        let r = rig.exchange(&post(&rig, &extra, &sent)).await;
        assert_eq!(r.status, want, "{name}: {}", r.head);
        assert!(!r.text().contains("session"), "{name} signed in");
    }
}

#[tokio::test]
async fn a_body_longer_than_its_length_and_a_pipelined_request_are_not_served() {
    let rig = Rig::start(Opts::default()).await;
    let body = signed_in_body();
    // A second request hidden behind the body's `Content-Length`.
    let hidden = format!(
        "{body}GET /papote/session HTTP/1.1\r\nHost: {}\r\n\r\n",
        rig.host
    );
    let r = rig
        .exchange(&post(
            &rig,
            &format!("Content-Length: {}\r\n", body.len()),
            &hidden,
        ))
        .await;
    assert_eq!(r.status, 200, "{}", r.head);
    let all = format!("{}\r\n\r\n{}", r.head, r.text());
    assert_eq!(
        all.matches("HTTP/1.1 ").count(),
        1,
        "one answer for one request"
    );
    // Two requests in one write: only the first is answered.
    let two = format!(
        "GET / HTTP/1.1\r\nHost: {0}\r\n\r\nGET /assets/app.js HTTP/1.1\r\nHost: {0}\r\n\r\n",
        rig.host
    );
    let r = rig.exchange(two.as_bytes()).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.text(), "<html>shell</html>");
}

#[tokio::test]
async fn the_body_limit_is_exactly_four_kib() {
    let rig = Rig::start(Opts::default()).await;
    let pad = |total: usize| {
        let base = signed_in_body();
        format!("{base}{}", " ".repeat(total - base.len()))
    };
    for (len, want) in [(4096, 200), (4097, 413)] {
        let b = pad(len);
        let r = rig
            .exchange(&post(&rig, &format!("Content-Length: {len}\r\n"), &b))
            .await;
        assert_eq!(r.status, want, "{len}: {}", r.head);
    }
    // 4096 bytes announced, fewer sent, then silence: not a hang and not a sign-in is tested in
    // `a_body_that_stops_arriving_is_given_up_on`.
}

#[tokio::test]
async fn malformed_heads_are_refused_with_400() {
    let rig = Rig::start(Opts::default()).await;
    let h = rig.host.clone();
    let long_target = format!("GET /{} HTTP/1.1\r\nHost: {h}\r\n\r\n", "a".repeat(2049));
    let many = format!(
        "GET / HTTP/1.1\r\nHost: {h}\r\n{}\r\n",
        "X-A: b\r\n".repeat(65)
    );
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("HTTP/0.9", b"GET /\r\n\r\n".to_vec()),
        (
            "HTTP/2 preface",
            b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec(),
        ),
        (
            "HTTP/2 version",
            format!("GET / HTTP/2\r\nHost: {h}\r\n\r\n").into_bytes(),
        ),
        (
            "HTTP/1.2",
            format!("GET / HTTP/1.2\r\nHost: {h}\r\n\r\n").into_bytes(),
        ),
        (
            "lower case version",
            format!("GET / http/1.1\r\nHost: {h}\r\n\r\n").into_bytes(),
        ),
        (
            "lower case method",
            format!("get / HTTP/1.1\r\nHost: {h}\r\n\r\n").into_bytes(),
        ),
        (
            "two spaces",
            format!("GET  / HTTP/1.1\r\nHost: {h}\r\n\r\n").into_bytes(),
        ),
        (
            "tab as separator",
            format!("GET\t/ HTTP/1.1\r\nHost: {h}\r\n\r\n").into_bytes(),
        ),
        ("empty request line", b"\r\n\r\n".to_vec()),
        (
            "long method",
            format!("{} / HTTP/1.1\r\nHost: {h}\r\n\r\n", "A".repeat(17)).into_bytes(),
        ),
        (
            "obs-fold continuation",
            format!("GET / HTTP/1.1\r\nHost: {h}\r\nX-A: b\r\n c\r\n\r\n").into_bytes(),
        ),
        (
            "fold after the request line",
            format!("GET / HTTP/1.1\r\n Host: {h}\r\n\r\n").into_bytes(),
        ),
        (
            "tab fold",
            format!("GET / HTTP/1.1\r\n\tHost: {h}\r\n\r\n").into_bytes(),
        ),
        (
            "header without colon",
            format!("GET / HTTP/1.1\r\nHost: {h}\r\nnocolon\r\n\r\n").into_bytes(),
        ),
        (
            "space before colon",
            format!("GET / HTTP/1.1\r\nHost : {h}\r\n\r\n").into_bytes(),
        ),
        (
            "empty header name",
            format!("GET / HTTP/1.1\r\nHost: {h}\r\n: x\r\n\r\n").into_bytes(),
        ),
        (
            "NUL in a value",
            format!("GET / HTTP/1.1\r\nHost: {h}\r\nX-A: a\0b\r\n\r\n").into_bytes(),
        ),
        (
            "control in a value",
            format!("GET / HTTP/1.1\r\nHost: {h}\r\nX-A: a\x01b\r\n\r\n").into_bytes(),
        ),
        (
            "bare LF in a value",
            format!("GET / HTTP/1.1\r\nHost: {h}\nX-A: b\r\n\r\n").into_bytes(),
        ),
        (
            "bare CR in a value",
            format!("GET / HTTP/1.1\r\nHost: {h}\rX-A: b\r\n\r\n").into_bytes(),
        ),
        (
            "DEL in a value",
            format!("GET / HTTP/1.1\r\nHost: {h}\r\nX-A: a\x7fb\r\n\r\n").into_bytes(),
        ),
        (
            "non-UTF-8 in a value",
            [
                format!("GET / HTTP/1.1\r\nHost: {h}\r\nX-A: ").as_bytes(),
                &[0xff, 0xfe],
                b"\r\n\r\n",
            ]
            .concat(),
        ),
        (
            "non-UTF-8 in the target",
            [
                b"GET /".as_slice(),
                &[0xc3, 0x28],
                format!(" HTTP/1.1\r\nHost: {h}\r\n\r\n").as_bytes(),
            ]
            .concat(),
        ),
        (
            "UTF-8 in the target",
            format!("GET /é HTTP/1.1\r\nHost: {h}\r\n\r\n").into_bytes(),
        ),
        ("target of 2049 bytes", long_target.into_bytes()),
        ("65 headers", many.into_bytes()),
    ];
    // A head that is never ended (lone LF line ends, a TLS hello in clear) gets no status: that
    // is the deadline tests' business.
    for (name, bytes) in cases {
        let r = rig.exchange(&bytes).await;
        assert_eq!(r.status, 400, "{name}: {}", r.head);
    }
    // After all of it the server still serves.
    assert_eq!(rig.get("/").await.status, 200);
}

#[tokio::test]
async fn a_head_of_exactly_the_limit_without_its_end_is_431_and_a_bigger_one_never_succeeds() {
    let rig = Rig::start(Opts::default()).await;
    let start = format!("GET / HTTP/1.1\r\nHost: {}\r\nX-A: ", rig.host);
    let exact = format!("{start}{}", "a".repeat(16 * 1024 - start.len()));
    assert_eq!(exact.len(), 16 * 1024);
    assert_eq!(rig.exchange(exact.as_bytes()).await.status, 431);
    // A bigger head: the answer may be lost to a reset, but it is never a success.
    let big = format!("{start}{}\r\n\r\n", "a".repeat(64 * 1024));
    let r = rig.exchange(big.as_bytes()).await;
    assert!(r.status == 431 || r.status == 0, "{}", r.head);
    // Terminated just inside the limit it is a request like any other.
    let fits = format!("{start}{}\r\n\r\n", "a".repeat(16 * 1024 - start.len() - 4));
    assert_eq!(fits.len(), 16 * 1024);
    assert_eq!(rig.exchange(fits.as_bytes()).await.status, 200);
    assert_eq!(rig.get("/").await.status, 200);
}

#[tokio::test]
async fn other_methods_get_405_with_no_cors_headers() {
    let rig = Rig::start(Opts::default()).await;
    for method in [
        "PUT", "PATCH", "TRACE", "CONNECT", "OPTIONS", "PROPFIND", "PURGE",
    ] {
        for target in ["/", "/papote/session", "/assets/app.js"] {
            let r = rig
                .request(
                    method,
                    target,
                    "Origin: https://evil.example\r\nAccess-Control-Request-Method: POST\r\n\
                     Access-Control-Request-Headers: content-type\r\n",
                )
                .await;
            assert_eq!(r.status, 405, "{method} {target}: {}", r.head);
            assert!(
                r.header("Access-Control-Allow-Origin").is_none(),
                "{method} {target}"
            );
            assert!(r.header("Access-Control-Allow-Methods").is_none());
            assert!(r.header("Access-Control-Allow-Credentials").is_none());
        }
    }
    // A foreign page's POST is refused and gets no CORS header either, so it reads nothing.
    let r = rig
        .request(
            "POST",
            "/papote/session",
            "Origin: https://evil.example\r\nContent-Length: 0\r\n",
        )
        .await;
    assert_eq!(r.status, 403);
    assert!(r.header("Access-Control-Allow-Origin").is_none());
}

#[tokio::test]
async fn an_absolute_form_target_is_never_a_route_to_somewhere_else() {
    let rig = Rig::start(Opts::default()).await;
    let h = rig.host.clone();
    // A wrong Host is refused first, whatever the target says.
    let req = format!("GET http://{h}/ HTTP/1.1\r\nHost: evil.example\r\n\r\n");
    assert_eq!(rig.exchange(req.as_bytes()).await.status, 403);
    // The right Host with an absolute target: not a path, so not a file.
    let req = format!("GET http://evil.example/ HTTP/1.1\r\nHost: {h}\r\n\r\n");
    assert_eq!(rig.exchange(req.as_bytes()).await.status, 400);
    let req = format!("GET * HTTP/1.1\r\nHost: {h}\r\n\r\n");
    assert_eq!(rig.exchange(req.as_bytes()).await.status, 400);
}

#[tokio::test]
async fn a_head_request_has_the_length_and_no_body_and_http_1_0_is_served_the_same() {
    let rig = Rig::start(Opts::default()).await;
    let r = rig.request("HEAD", "/assets/app.js", "").await;
    assert_eq!(r.status, 200);
    assert!(r.body.is_empty());
    assert_eq!(r.header("Content-Length").as_deref(), Some("14"));
    let req = format!("GET / HTTP/1.0\r\nHost: {}\r\n\r\n", rig.host);
    let r = rig.exchange(req.as_bytes()).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.header("Connection").as_deref(), Some("close"));
}
