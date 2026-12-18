//! The provider against a local stand-in of the API on 127.0.0.1 that answers badly: streams
//! cut short or garbled, event types it does not know, errors mid-stream, rate limits and
//! overloads, bodies that are not what they claim. Every case ends in a normalized event or a
//! [`ProviderError`] of the right kind, never a hang or a panic, and never with the key in it.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{
    ModelRequest, Provider, ProviderError, ProviderErrorKind, ProviderEvent,
};
use papote_core::time::Timestamp;
use papote_provider_anthropic::{AnthropicNetwork, AnthropicProvider, KeySource, NetworkConfig};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const KEY: &str = "sk-test-hostile-0000";

/// Serves each response once, in order, each written in `pieces` writes. Returns the base URL
/// and the count of requests received.
async fn serve(responses: Vec<Vec<u8>>, pieces: usize) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    tokio::spawn(async move {
        for response in responses {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            read_request(&mut sock).await;
            seen.fetch_add(1, Ordering::SeqCst);
            write_in_pieces(&mut sock, &response, pieces).await;
            let _ = sock.shutdown().await;
        }
    });
    (format!("http://{addr}"), count)
}

/// Reads one request from `sock`: until its headers and the body they announce are in, or the
/// client stops sending.
async fn read_request(sock: &mut TcpStream) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = sock.read(&mut chunk).await.unwrap_or(0);
        buf.extend_from_slice(&chunk[..n]);
        if n == 0 || is_whole(&buf) {
            return;
        }
    }
}

/// Whether `buf` holds a whole request: its headers, then as many bytes as its
/// `content-length` says (none without one).
fn is_whole(buf: &[u8]) -> bool {
    let text = String::from_utf8_lossy(buf);
    let Some(end) = text.find("\r\n\r\n") else {
        return false;
    };
    let len = text
        .lines()
        .find_map(|l| {
            l.to_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    buf.len() >= end + 4 + len
}

/// Writes `response` in `pieces` writes (at least one), stopping when the client has gone.
async fn write_in_pieces(sock: &mut TcpStream, response: &[u8], pieces: usize) {
    let size = response.len().div_ceil(pieces.max(1)).max(1);
    for part in response.chunks(size) {
        if sock.write_all(part).await.is_err() {
            return;
        }
        let _ = sock.flush().await;
    }
}

fn provider(base_url: String) -> impl Provider {
    let network = AnthropicNetwork::new(NetworkConfig {
        base_url,
        key: KeySource::env_only(Some(KEY.into())),
        max_retries: 1,
        first_backoff: Duration::from_millis(5),
    })
    .unwrap();
    AnthropicProvider::new(network)
}

fn request() -> ModelRequest {
    ModelRequest {
        model: "claude-sonnet-5-5".into(),
        system: "Be brief.".into(),
        messages: vec![Message {
            id: MessageId::parse(&format!("m_{:026}", 1)).unwrap(),
            conversation_id: ConversationId::parse(&format!("c_{:026}", 1)).unwrap(),
            turn_id: RunId::parse(&format!("r_{:026}", 1)).unwrap(),
            role: Role::User,
            status: MessageStatus::Complete,
            created_at: Timestamp(0),
            blocks: vec![Block::Text { text: "Hi".into() }],
            prompt_sources: None,
        }],
        tools: vec![],
        max_tokens: 64,
        effort: None,
        attachments: Default::default(),
    }
}

fn http(status: &str, headers: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// An SSE body of these events, each `event: <type>` then `data: <json>`.
fn sse(events: &[Value]) -> String {
    events
        .iter()
        .map(|e| {
            format!(
                "event: {}\ndata: {e}\n\n",
                e["type"].as_str().unwrap_or("x")
            )
        })
        .collect()
}

fn ok_sse(body: &str) -> Vec<u8> {
    http("200 OK", "content-type: text/event-stream\r\n", body)
}

fn start() -> Value {
    json!({"type":"message_start","message":{"usage":{"input_tokens":3,"output_tokens":1}}})
}

fn text(t: &str) -> Value {
    json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":t}})
}

fn stop() -> Value {
    json!({"type":"message_stop"})
}

/// Everything the stream yields, the error (if any) last. Fails on a hang.
async fn drain(p: &impl Provider) -> (Vec<ProviderEvent>, Option<ProviderError>) {
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut stream = match p.stream(&request()).await {
            Ok(s) => s,
            Err(e) => return (Vec::new(), Some(e)),
        };
        let mut events = Vec::new();
        while let Some(item) = stream.next_event().await {
            match item {
                Ok(e) => events.push(e),
                Err(e) => {
                    assert!(
                        stream.next_event().await.is_none(),
                        "nothing after an error"
                    );
                    return (events, Some(e));
                }
            }
        }
        (events, None)
    })
    .await
    .expect("the stream hung")
}

fn texts(events: &[ProviderEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

async fn run(body: String) -> (Vec<ProviderEvent>, Option<ProviderError>) {
    let (url, _) = serve(vec![ok_sse(&body)], 7).await;
    drain(&provider(url)).await
}

#[tokio::test]
async fn unknown_events_and_fields_are_skipped() {
    let body = sse(&[
        start(),
        json!({"type":"future_event","payload":[1,2,3]}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","id":"x"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"citations_delta","citation":{}}}),
        text("Hel"),
        json!({"type":"ping"}),
        text("lo"),
        json!({"type":"content_block_stop","index":0,"extra":true}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn","novel":1},"usage":{"output_tokens":"many"}}),
        stop(),
    ]) + ": a comment\n\nid: 9\nretry: 10\n\n";
    let (events, err) = run(body).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), "Hello");
    assert_eq!(
        events.last(),
        Some(&ProviderEvent::Finished("end_turn".into()))
    );
}

#[tokio::test]
async fn crlf_line_ends_and_a_huge_delta_are_read() {
    let big = "🙂".repeat(1_000_000);
    let body = sse(&[start(), text(&big), stop()]).replace('\n', "\r\n");
    let (events, err) = run(body).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), big);
}

#[tokio::test]
async fn a_stream_cut_short_is_unavailable_after_the_text_it_gave() {
    for cut in [
        sse(&[start(), text("Half")]),
        sse(&[start(), text("Half")]) + "event: content_block_delta\ndata: {\"type\":\"content_bl",
        sse(&[
            start(),
            text("Half"),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t","name":"x__y"}}),
        ]),
    ] {
        let (events, err) = run(cut).await;
        assert_eq!(texts(&events), "Half");
        let err = err.expect("an error");
        assert!(
            matches!(
                err.kind,
                ProviderErrorKind::Unavailable | ProviderErrorKind::Other
            ),
            "{err:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, ProviderEvent::Finished(_)))
        );
    }
}

#[tokio::test]
async fn garbled_frames_fail_the_stream() {
    for (bad, what) in [
        ("data: {not json}\n\n".to_owned(), "not JSON"),
        ("data: \u{fffd}\u{fffd}\n\n".to_owned(), "not JSON"),
        (
            sse(&[
                json!({"type":"content_block_delta","index":4,"delta":{"type":"input_json_delta","partial_json":"{"}}),
            ]),
            "orphan",
        ),
        (
            sse(&[
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t","name":"x__y"}}),
                json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"a\": "}}),
                json!({"type":"content_block_stop","index":1}),
            ]),
            "tool input",
        ),
        (
            sse(&[json!({"type":"content_block_start","index":0})]),
            "content_block_start",
        ),
    ] {
        let body = sse(&[start(), text("ok")]) + &bad + &sse(&[stop()]);
        let (events, err) = run(body).await;
        assert_eq!(texts(&events), "ok", "{what}");
        let err = err.unwrap_or_else(|| panic!("{what}: no error"));
        assert!(err.message.contains(what), "{what}: {err:?}");
    }
    // Raw bytes that are not UTF-8 do not panic the decoder.
    let mut raw = b"data: ".to_vec();
    raw.extend_from_slice(&[0xff, 0xfe, 0x00, 0xc3]);
    raw.extend_from_slice(b"\n\n");
    let (url, _) = serve(vec![http_bytes(&raw)], 3).await;
    let (_, err) = drain(&provider(url)).await;
    assert!(err.is_some());
}

fn http_bytes(body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

#[tokio::test]
async fn an_error_event_mid_stream_keeps_its_kind_and_hides_the_key() {
    for (kind, expected) in [
        ("overloaded_error", ProviderErrorKind::Unavailable),
        ("api_error", ProviderErrorKind::Unavailable),
        ("rate_limit_error", ProviderErrorKind::RateLimit),
        ("authentication_error", ProviderErrorKind::Authentication),
        ("invalid_request_error", ProviderErrorKind::Other),
        ("brand_new_error", ProviderErrorKind::Other),
    ] {
        let error =
            json!({"type":"error","error":{"type":kind,"message":format!("bad key {KEY} here")}});
        let (events, err) = run(sse(&[start(), text("Some"), error, text("more"), stop()])).await;
        assert_eq!(texts(&events), "Some", "{kind}: nothing after the error");
        let err = err.expect("an error");
        assert_eq!(err.kind, expected, "{kind}");
        assert!(
            !err.message.contains(KEY),
            "{kind}: the key leaked: {}",
            err.message
        );
    }
}

#[tokio::test]
async fn http_failures_map_to_kinds_with_their_wait() {
    let cases: Vec<(Vec<u8>, ProviderErrorKind, Option<u32>, usize)> = vec![
        (
            http(
                "400 Bad Request",
                "",
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"prompt is too long: 300000 tokens"}}"#,
            ),
            ProviderErrorKind::ContextFull,
            None,
            1,
        ),
        (
            http("401 Unauthorized", "", "{}"),
            ProviderErrorKind::Authentication,
            None,
            1,
        ),
        (
            http("403 Forbidden", "", "<html>no</html>"),
            ProviderErrorKind::Authentication,
            None,
            1,
        ),
        // A rate limit is tried again (max_retries 1); a date is not a wait it reads.
        (
            http(
                "429 Too Many Requests",
                "retry-after: Wed, 21 Oct 2026 07:28:00 GMT\r\n",
                "",
            ),
            ProviderErrorKind::RateLimit,
            None,
            2,
        ),
        // A wait longer than a minute is the person's: not waited for, said.
        (
            http(
                "429 Too Many Requests",
                "retry-after:   120  \r\n",
                "not json",
            ),
            ProviderErrorKind::RateLimit,
            Some(120),
            1,
        ),
        (
            http("404 Not Found", "", ""),
            ProviderErrorKind::Other,
            None,
            1,
        ),
    ];
    for (response, kind, wait, calls) in cases {
        let (url, count) = serve(vec![response.clone(), response], 1).await;
        let (events, err) = drain(&provider(url)).await;
        assert!(events.is_empty());
        let err = err.expect("an error");
        assert_eq!((err.kind, err.retry_after_seconds), (kind, wait), "{err:?}");
        assert_eq!(count.load(Ordering::SeqCst), calls);
        assert!(!err.message.contains(KEY));
    }

    // Overloaded or failing servers are retried once (max_retries 1), then reported.
    for status in [
        "500 Internal Server Error",
        "529 Overloaded",
        "503 Service Unavailable",
    ] {
        let busy = http(status, "", "<html>busy</html>");
        let (url, count) = serve(vec![busy.clone(), busy], 1).await;
        let (_, err) = drain(&provider(url)).await;
        let err = err.expect("an error");
        assert_eq!(err.kind, ProviderErrorKind::Unavailable, "{status}");
        assert_eq!(count.load(Ordering::SeqCst), 2, "{status}: retried once");
    }
    // A retry that succeeds streams normally.
    let busy = http("529 Overloaded", "", "");
    let fine = ok_sse(&sse(&[start(), text("Back"), stop()]));
    let (url, count) = serve(vec![busy, fine], 2).await;
    let (events, err) = drain(&provider(url)).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), "Back");
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_success_whose_body_is_not_a_stream_is_unavailable() {
    for body in ["", r#"{"type":"message","content":[]}"#, "\n\n\n\n"] {
        let (url, _) = serve(
            vec![http("200 OK", "content-type: application/json\r\n", body)],
            1,
        )
        .await;
        let (events, err) = drain(&provider(url)).await;
        assert!(events.is_empty(), "{body:?}");
        let err = err.expect("an error");
        assert!(
            matches!(
                err.kind,
                ProviderErrorKind::Unavailable | ProviderErrorKind::Other
            ),
            "{body:?}: {err:?}"
        );
    }
}

#[tokio::test]
async fn a_server_that_hangs_up_or_is_gone_is_unavailable() {
    // Accepts, reads the request, closes without a word.
    let (url, count) = serve(vec![Vec::new(), Vec::new()], 1).await;
    let (_, err) = drain(&provider(url)).await;
    assert_eq!(err.expect("an error").kind, ProviderErrorKind::Unavailable);
    assert!(count.load(Ordering::SeqCst) >= 1);
    // Nothing listens there (port 9, discard, is closed on a test machine).
    let (_, err) = drain(&provider("http://127.0.0.1:9".into())).await;
    let err = err.expect("an error");
    assert_eq!(err.kind, ProviderErrorKind::Unavailable);
    assert!(!err.message.contains(KEY));
}
