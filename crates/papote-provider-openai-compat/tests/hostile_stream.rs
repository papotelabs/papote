//! The provider against a local stand-in on 127.0.0.1 that answers badly: streams cut short or
//! garbled, oversized lines, unknown fields, error chunks mid-stream, bodies that are not what
//! they claim, a server that hangs up. Every case ends in a normalized event or a
//! [`ProviderError`] of the right kind, never a hang or a panic, and never with the key in it.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.

use crate::common;

use common::*;
use papote_core::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use serde_json::json;

async fn run(body: String) -> (Vec<ProviderEvent>, Option<ProviderError>) {
    let (url, _) = serve(vec![ok_sse(&body)], 7).await;
    drain(&provider_at(url)).await
}

#[tokio::test]
async fn unknown_fields_comments_and_empty_choices_are_skipped() {
    let body = sse(&[
        json!({"id": "x", "choices": [], "system_fingerprint": "fp", "future": [1, 2]}),
        delta(json!({"role": "assistant", "refusal": null, "novel": {"a": 1}})),
        text("Hel"),
        json!({"choices": [{"index": 0, "delta": {"content": "lo", "logprobs": null}}], "usage": null}),
        json!({"choices": [{"index": 0, "delta": {"content": null}, "finish_reason": "stop"}]}),
        json!({"choices": [], "usage": {"prompt_tokens": "many", "completion_tokens": -1}}),
    ]) + ": keep-alive\n\nid: 9\nretry: 10\n\nevent: ping\n\n"
        + DONE;
    let (events, err) = run(body).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), "Hello");
    assert_eq!(events.last(), Some(&ProviderEvent::Finished("stop".into())));
}

#[tokio::test]
async fn crlf_line_ends_and_a_huge_delta_are_read() {
    let big = "🙂".repeat(500_000);
    let body = (sse(&[text(&big), finish("length")]) + DONE).replace('\n', "\r\n");
    let (events, err) = run(body).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), big);
    assert_eq!(
        events.last(),
        Some(&ProviderEvent::Finished("length".into()))
    );
}

#[tokio::test]
async fn an_oversized_line_fails_the_stream_after_the_text_it_gave() {
    let mut body = sse(&[text("ok")]) + "data: ";
    body.push_str(&"x".repeat(5 * 1024 * 1024));
    let (events, err) = run(body).await;
    assert_eq!(texts(&events), "ok");
    let err = err.expect("an error");
    assert_eq!(err.kind, ProviderErrorKind::Unavailable);
    assert!(err.message.contains("MiB"), "{err:?}");
}

#[tokio::test]
async fn a_stream_cut_short_is_unavailable_after_the_text_it_gave() {
    for cut in [
        sse(&[text("Half")]),
        sse(&[text("Half")]) + "data: {\"choices\":[{\"del",
        sse(&[
            text("Half"),
            delta(
                json!({"tool_calls": [{"index": 0, "id": "c", "function": {"name": "x__y", "arguments": "{"}}]}),
            ),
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
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, ProviderEvent::ToolCall { .. }))
        );
    }
}

#[tokio::test]
async fn garbled_chunks_fail_the_stream() {
    for (bad, what) in [
        ("data: {not json}\n\n".to_owned(), "not JSON"),
        ("data: \u{fffd}\u{fffd}\n\n".to_owned(), "not JSON"),
        ("data: [1,2]\n\n".to_owned(), "not an object"),
        (
            sse(&[
                delta(
                    json!({"tool_calls": [{"index": 0, "id": "c", "function": {"name": "x__y", "arguments": "{\"a\": "}}]}),
                ),
                finish("tool_calls"),
            ]),
            "tool input",
        ),
        (
            sse(&[
                delta(
                    json!({"tool_calls": [{"index": 0, "id": "c", "function": {"arguments": "{}"}}]}),
                ),
                finish("tool_calls"),
            ]),
            "without a name",
        ),
    ] {
        let body = sse(&[text("ok")]) + &bad + &sse(&[finish("stop")]) + DONE;
        let (events, err) = run(body).await;
        assert_eq!(texts(&events), "ok", "{what}");
        let err = err.unwrap_or_else(|| panic!("{what}: no error"));
        assert!(err.message.contains(what), "{what}: {err:?}");
    }
    // Raw bytes that are not UTF-8 do not panic the decoder.
    let mut raw = b"data: ".to_vec();
    raw.extend_from_slice(&[0xff, 0xfe, 0x00, 0xc3]);
    raw.extend_from_slice(b"\n\n");
    let (url, _) = serve(
        vec![http_bytes(
            "200 OK",
            "content-type: text/event-stream\r\n",
            &raw,
        )],
        3,
    )
    .await;
    let (_, err) = drain(&provider_at(url)).await;
    assert!(err.is_some());
}

#[tokio::test]
async fn an_error_chunk_mid_stream_keeps_its_kind_and_hides_the_key() {
    for (kind, expected) in [
        ("server_error", ProviderErrorKind::Unavailable),
        ("rate_limit_exceeded", ProviderErrorKind::RateLimit),
        ("authentication_error", ProviderErrorKind::Authentication),
        ("invalid_request_error", ProviderErrorKind::Other),
        ("brand_new_error", ProviderErrorKind::Other),
    ] {
        let error = json!({"error": {"type": kind, "message": format!("bad key {KEY} here")}});
        let body = sse(&[text("Some"), error, text("more"), finish("stop")]) + DONE;
        let (events, err) = run(body).await;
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
    // The answer, the kind and wait it ends in, and how many requests that took: a rate limit
    // with no readable wait is tried again (the config allows one retry), one whose wait is over
    // the cap is not waited for but reported with it.
    let cases: Vec<(Vec<u8>, ProviderErrorKind, Option<u32>, usize)> = vec![
        (
            http(
                "400 Bad Request",
                "",
                r#"{"error":{"message":"This model's maximum context length is 128000 tokens","type":"invalid_request_error","code":"context_length_exceeded"}}"#,
            ),
            ProviderErrorKind::ContextFull,
            None,
            1,
        ),
        (
            http("403 Forbidden", "", "<html>no</html>"),
            ProviderErrorKind::Authentication,
            None,
            1,
        ),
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
    for (response, kind, wait, requests) in cases {
        let (url, seen) = serve(vec![response.clone(), response], 1).await;
        let (events, err) = drain(&provider_at(url)).await;
        assert!(
            events.iter().all(|e| matches!(e, ProviderEvent::Usage(_))),
            "{events:?}"
        );
        let err = err.expect("an error");
        assert_eq!((err.kind, err.retry_after_seconds), (kind, wait), "{err:?}");
        assert_eq!(seen.lock().unwrap().len(), requests, "{err:?}");
        assert!(!err.message.contains(KEY));
    }
    // An error body without end is not read whole.
    let endless = format!(
        "HTTP/1.1 400 Bad Request\r\ncontent-length: {}\r\n\r\n{}",
        200_000,
        "x".repeat(200_000)
    );
    let (url, _) = serve(vec![endless.into_bytes()], 50).await;
    let (_, err) = drain(&provider_at(url)).await;
    let err = err.expect("an error");
    assert!(err.message.contains("was dropped"), "{err:?}");
}

#[tokio::test]
async fn a_success_whose_body_is_not_a_stream_is_unavailable() {
    for body in [
        "",
        r#"{"choices":[{"message":{"role":"assistant","content":"Hi"}}]}"#,
        "\n\n\n\n",
    ] {
        let (url, _) = serve(
            vec![http("200 OK", "content-type: application/json\r\n", body)],
            1,
        )
        .await;
        let (events, err) = drain(&provider_at(url)).await;
        assert!(
            events.iter().all(|e| matches!(e, ProviderEvent::Usage(_))),
            "{body:?}: {events:?}"
        );
        let err = err.expect("an error");
        assert_eq!(
            err.kind,
            ProviderErrorKind::Unavailable,
            "{body:?}: {err:?}"
        );
    }
}

#[tokio::test]
async fn a_server_that_hangs_up_or_is_gone_is_unavailable() {
    // Accepts, reads the request, closes without a word.
    let (url, seen) = serve(vec![Vec::new(), Vec::new()], 1).await;
    let (_, err) = drain(&provider_at(url)).await;
    assert_eq!(err.expect("an error").kind, ProviderErrorKind::Unavailable);
    assert!(!seen.lock().unwrap().is_empty());
    // Nothing listens there (port 9, discard, is closed on a test machine).
    let (_, err) = drain(&provider_at("http://127.0.0.1:9/v1".into())).await;
    let err = err.expect("an error");
    assert_eq!(err.kind, ProviderErrorKind::Unavailable);
    assert!(!err.message.contains(KEY));
}
