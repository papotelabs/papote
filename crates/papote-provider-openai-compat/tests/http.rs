//! The three layers together, and the model listing, against a local HTTP server on 127.0.0.1
//! playing an OpenAI-compatible service.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.

use crate::common;

use common::*;
use papote_core::provider::{Provider, ProviderErrorKind, ProviderEvent, Usage};
use papote_provider_openai_compat::{CompatConfig, CompatNetwork};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[tokio::test]
async fn streams_text_and_usage_to_done() {
    let body = sse(&[
        delta(json!({"role": "assistant", "content": ""})),
        text("Hel"),
        text("lo"),
        finish("stop"),
        json!({"choices": [], "usage": {"prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7}}),
    ]) + DONE;
    let (url, seen) = serve(vec![ok_sse(&body)], 5).await;
    let mut config = config(url);
    config
        .extra_headers
        .insert("x-client-name".into(), "papote".into());
    let (events, err) = drain(&provider_with(config)).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), "Hello");
    assert_eq!(
        events[events.len() - 2..],
        [
            ProviderEvent::Usage(Usage {
                input_tokens: 5,
                output_tokens: 2,
                ..Usage::default()
            }),
            ProviderEvent::Finished("stop".into()),
        ]
    );
    let raw = seen.lock().unwrap()[0].clone();
    let lower = raw.to_lowercase();
    assert!(lower.starts_with("post /v1/chat/completions "), "{raw}");
    assert!(raw.contains(&format!("Bearer {KEY}")));
    assert!(lower.contains("x-client-name: papote"));
    let sent = body_of(&raw);
    assert_eq!(sent["stream"], true);
    assert_eq!(sent["stream_options"], json!({"include_usage": true}));
    assert_eq!(
        sent["messages"][0],
        json!({"role": "system", "content": "Be brief."})
    );
    assert_eq!(
        sent["messages"][1],
        json!({"role": "user", "content": "Hi"})
    );
}

/// The tool-call chunks of one call, its arguments cut in three.
fn split_call(index: u64, id: &str, name: &str, args: [&str; 3]) -> Vec<serde_json::Value> {
    let first = json!({"tool_calls": [{"index": index, "id": id, "type": "function",
        "function": {"name": name, "arguments": args[0]}}]});
    let rest = |a: &str| json!({"tool_calls": [{"index": index, "function": {"arguments": a}}]});
    vec![delta(first), delta(rest(args[1])), delta(rest(args[2]))]
}

fn calls(events: &[ProviderEvent]) -> Vec<(String, String, serde_json::Value)> {
    events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::ToolCall { id, name, input } => {
                Some((id.clone(), name.clone(), input.clone()))
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_tool_call_split_across_chunks_and_writes_is_whole() {
    let mut chunks = vec![text("Reading.")];
    chunks.extend(split_call(
        0,
        "call_1",
        "files__read",
        ["{\"pa", "th\": \"src/", "lib.rs\"}"],
    ));
    chunks.push(finish("tool_calls"));
    // Written a few bytes at a time: the SSE frames themselves arrive in pieces.
    let (url, _) = serve(vec![ok_sse(&(sse(&chunks) + DONE))], 97).await;
    let (events, err) = drain(&provider_at(url)).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), "Reading.");
    assert_eq!(
        calls(&events),
        [(
            "call_1".into(),
            "files__read".into(),
            json!({"path": "src/lib.rs"})
        )]
    );
    assert_eq!(
        events.last(),
        Some(&ProviderEvent::Finished("tool_calls".into()))
    );
}

#[tokio::test]
async fn two_parallel_tool_calls_are_kept_apart_by_index() {
    let a = split_call(0, "call_a", "files__read", ["{\"path\"", ": \"a", ".rs\"}"]);
    let b = split_call(1, "call_b", "files__search", ["{", "\"query\": ", "\"x\"}"]);
    // Interleaved, as a service streaming both at once may send them.
    let chunks = [&a[0], &b[0], &a[1], &b[1], &b[2], &a[2]]
        .into_iter()
        .cloned()
        .chain([finish("tool_calls")])
        .collect::<Vec<_>>();
    let (url, _) = serve(vec![ok_sse(&(sse(&chunks) + DONE))], 3).await;
    let (events, err) = drain(&provider_at(url)).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(
        calls(&events),
        [
            (
                "call_a".into(),
                "files__read".into(),
                json!({"path": "a.rs"})
            ),
            (
                "call_b".into(),
                "files__search".into(),
                json!({"query": "x"})
            ),
        ]
    );
}

#[tokio::test]
async fn a_refused_key_is_an_authentication_failure() {
    let refused = http(
        "401 Unauthorized",
        "content-type: application/json\r\n",
        r#"{"error":{"message":"Incorrect API key","type":"invalid_request_error","code":"invalid_api_key"}}"#,
    );
    let (url, seen) = serve(vec![refused], 1).await;
    let (_, err) = drain(&provider_at(url)).await;
    let err = err.expect("an error");
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert_eq!(err.message, "Incorrect API key");
    assert_eq!(seen.lock().unwrap().len(), 1, "not retried");
}

#[tokio::test]
async fn a_rate_limit_asking_a_long_wait_is_reported_with_it_and_hides_the_key() {
    // Over the cap (a minute): the person takes the wait, the card says it.
    let limited = http(
        "429 Too Many Requests",
        "retry-after: 3600\r\n",
        &format!(
            r#"{{"error":{{"message":"slow down {KEY}","type":"requests","code":"rate_limit_exceeded"}}}}"#
        ),
    );
    let (url, seen) = serve(vec![limited.clone(), limited], 1).await;
    let (_, err) = drain(&provider_at(url)).await;
    let err = err.expect("an error");
    assert_eq!(err.kind, ProviderErrorKind::RateLimit);
    assert_eq!(err.retry_after_seconds, Some(3600));
    assert!(!err.message.contains(KEY), "{}", err.message);
    assert_eq!(seen.lock().unwrap().len(), 1, "not waited for, not retried");
}

#[tokio::test]
async fn a_rate_limit_is_retried_after_the_wait_asked_then_streams() {
    for header in ["retry-after-ms: 5\r\n", "retry-after: 0\r\n", ""] {
        let limited = http(
            "429 Too Many Requests",
            header,
            r#"{"error":{"message":"slow","type":"requests","code":"rate_limit_exceeded"}}"#,
        );
        let fine = ok_sse(&(sse(&[text("Back"), finish("stop")]) + DONE));
        let (url, seen) = serve(vec![limited, fine], 1).await;
        let (events, err) = drain(&provider_at(url)).await;
        assert!(err.is_none(), "{header:?}: {err:?}");
        assert_eq!(texts(&events), "Back", "{header:?}");
        assert_eq!(seen.lock().unwrap().len(), 2, "{header:?}");
    }
}

#[tokio::test]
async fn a_spent_quota_is_not_retried_even_with_a_429() {
    let spent = http(
        "429 Too Many Requests",
        "x-should-retry: false\r\n",
        r#"{"error":{"message":"pay","type":"insufficient_quota","code":"insufficient_quota"}}"#,
    );
    let (url, seen) = serve(vec![spent.clone(), spent], 1).await;
    let (_, err) = drain(&provider_at(url)).await;
    assert_eq!(err.expect("an error").kind, ProviderErrorKind::Other);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

fn usage_chunk(prompt: u64, completion: u64) -> Value {
    json!({"choices": [], "usage": {"prompt_tokens": prompt, "completion_tokens": completion}})
}

#[tokio::test]
async fn the_input_is_reported_before_any_answer_and_the_services_counts_follow() {
    let body = sse(&[text("Hi"), finish("stop"), usage_chunk(11, 2)]) + DONE;
    let (url, _) = serve(vec![ok_sse(&body)], 1).await;
    let (events, err) = drain(&provider_at(url)).await;
    assert!(err.is_none(), "{err:?}");
    let usages: Vec<(u64, u64)> = events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::Usage(u) => Some((u.input_tokens, u.output_tokens)),
            _ => None,
        })
        .collect();
    assert_eq!(usages.len(), 2, "the estimate, then the service's counts");
    assert!(usages[0].0 > 0 && usages[0].1 == 0, "{usages:?}");
    assert_eq!(usages[1], (11, 2), "the whole usage, to replace the first");
    assert!(
        matches!(events.first(), Some(ProviderEvent::Usage(_))),
        "known before the first text"
    );
}

#[tokio::test]
async fn a_service_that_reports_no_usage_is_still_charged_for_what_it_was_sent() {
    let (url, _) = serve(
        vec![ok_sse(
            &(sse(&[text("Hello there"), finish("stop")]) + DONE),
        )],
        1,
    )
    .await;
    let (events, err) = drain(&provider_at(url)).await;
    assert!(err.is_none(), "{err:?}");
    let last = events.iter().rev().find_map(|e| match e {
        ProviderEvent::Usage(u) => Some(*u),
        _ => None,
    });
    let last = last.expect("a usage");
    assert!(last.input_tokens > 0 && last.output_tokens > 0, "{last:?}");
}

#[tokio::test]
async fn a_server_error_is_retried_then_reported_as_unavailable() {
    let busy = http(
        "500 Internal Server Error",
        "",
        r#"{"error":{"message":"boom","type":"server_error"}}"#,
    );
    let (url, seen) = serve(vec![busy.clone(), busy], 1).await;
    let (_, err) = drain(&provider_at(url)).await;
    assert_eq!(err.expect("an error").kind, ProviderErrorKind::Unavailable);
    assert_eq!(
        seen.lock().unwrap().len(),
        2,
        "retried once (max_retries 1)"
    );

    let unavailable = http("503 Service Unavailable", "", "<html>busy</html>");
    let fine = ok_sse(&(sse(&[text("Back"), finish("stop")]) + DONE));
    let (url, seen) = serve(vec![unavailable, fine], 1).await;
    let (events, err) = drain(&provider_at(url)).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), "Back");
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_missing_key_fails_without_a_call_and_says_how_to_set_it() {
    let mut config = CompatConfig::new("http://127.0.0.1:9/v1", None);
    config.missing_key_message = "no key: set EXAMPLE_API_KEY".into();
    let network = CompatNetwork::new(config.clone()).unwrap();
    let (_, err) = drain(&provider_with(config)).await;
    let err = err.expect("an error");
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert_eq!(err.message, "no key: set EXAMPLE_API_KEY");
    let listed = network.list_models().await.unwrap_err();
    assert_eq!(listed.kind, ProviderErrorKind::Authentication);
}

#[tokio::test]
async fn a_config_that_wants_no_key_sends_no_authorization_header() {
    let body = sse(&[text("ok"), finish("stop")]) + DONE;
    let (url, seen) = serve(vec![ok_sse(&body)], 2).await;
    let mut config = CompatConfig::new(url, None);
    config.key_required = false;
    let (events, err) = drain(&provider_with(config)).await;
    assert!(err.is_none(), "{err:?}");
    assert_eq!(texts(&events), "ok");
    let raw = seen.lock().unwrap()[0].to_lowercase();
    assert!(raw.starts_with("post /v1/chat/completions "), "{raw}");
    assert!(!raw.contains("authorization"), "{raw}");
}

#[tokio::test]
async fn lists_the_models_with_their_raw_entries() {
    let list = json!({"object": "list", "data": [
        {"id": "model-large", "object": "model", "capabilities": {"function_calling": true, "vision": false}},
        {"id": "model-small", "object": "model", "capabilities": {"function_calling": false}},
    ]});
    let (url, seen) = serve(
        vec![http(
            "200 OK",
            "content-type: application/json\r\n",
            &list.to_string(),
        )],
        2,
    )
    .await;
    let network = CompatNetwork::new(config(url)).unwrap();
    let models = network.list_models().await.unwrap();
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["model-large", "model-small"]);
    assert_eq!(models[0].raw["capabilities"]["function_calling"], true);
    let raw = seen.lock().unwrap()[0].clone();
    assert!(raw.starts_with("GET /v1/models "), "{raw}");
    assert!(raw.contains(&format!("Bearer {KEY}")));

    let refused = http("401 Unauthorized", "", r#"{"message":"Unauthorized"}"#);
    let (url, _) = serve(vec![refused], 1).await;
    let err = CompatNetwork::new(config(url))
        .unwrap()
        .list_models()
        .await
        .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
}

#[tokio::test]
async fn dropping_the_stream_hangs_up_on_a_service_still_answering() {
    // Sends a first chunk, then goes on streaming until its writes fail: the client hung up.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        read_request(&mut sock).await;
        let chunk = |t: &str| {
            let data = format!("data: {}\n\n", text(t));
            format!("{:x}\r\n{data}\r\n", data.len())
        };
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n";
        sock.write_all(format!("{head}{}", chunk("Hi")).as_bytes())
            .await
            .unwrap();
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if sock.write_all(chunk("more").as_bytes()).await.is_err() {
                return true;
            }
        }
        false
    });
    let p = provider_at(url);
    let mut stream = p.stream(&request()).await.unwrap();
    // The input estimate comes first: a call stopped from here on is not free.
    let usage = stream.next_event().await.unwrap().unwrap();
    assert!(
        matches!(usage, ProviderEvent::Usage(u) if u.input_tokens > 0),
        "{usage:?}"
    );
    let first = stream.next_event().await.unwrap().unwrap();
    assert_eq!(first, ProviderEvent::TextDelta("Hi".into()));
    drop(stream);
    assert!(server.await.unwrap(), "the cancel closed the connection");
}
