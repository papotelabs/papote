//! The provider's calls against a local HTTP server on 127.0.0.1 playing the API: streaming,
//! tool calls, retries, the key, cancellation.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.

use crate::common;

use common::{
    KEY, events, hello, http, ok_sse, provider, read_request, request, serve, text_of, with_key,
};
use papote_core::agent_file::Tier;
use papote_core::provider::{
    EventStream, Provider, ProviderError, ProviderErrorKind, ProviderEvent,
};
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::secret_store::{SecretStore, SecretText};
use papote_core::tiers::suggested_model;
use papote_provider_anthropic::KeySource;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
/// The JSON body of a raw request.
fn body_of(raw: &str) -> Value {
    let (_, body) = raw.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

#[tokio::test]
async fn streams_text_from_sse_and_asks_for_thinking_and_caching() {
    let (url, seen) = serve(vec![ok_sse(&hello())]).await;
    let out = events(&provider(url)).await;
    assert_eq!(text_of(&out), "Hello");
    assert_eq!(
        out.last(),
        Some(&ProviderEvent::Finished("end_turn".into()))
    );
    let raw = seen.lock().unwrap()[0].clone();
    let lower = raw.to_lowercase();
    assert!(lower.starts_with("post /v1/messages"));
    assert!(lower.contains(&format!("x-api-key: {KEY}")));
    assert!(lower.contains("anthropic-version: 2023-06-01"));
    let body = body_of(&raw);
    assert_eq!(body["stream"], true);
    assert_eq!(body["thinking"]["type"], "adaptive");
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
}

#[tokio::test]
async fn thinking_and_parallel_tool_calls_stream_whole_with_their_usage() {
    let answer = [
        json!({"type":"message_start","message":{"usage":{"input_tokens":20,"output_tokens":1,"cache_read_input_tokens":1000,"cache_creation_input_tokens":300}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Two files."}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_a","name":"files__read","input":{}}}),
        json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":"}}),
        json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_b","name":"files__read","input":{}}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"b\"}"}}),
        json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"a\"}"}}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":60}}),
        json!({"type":"message_stop"}),
    ];
    let (url, _) = serve(vec![ok_sse(&answer)]).await;
    let p = provider(url);
    let out = events(&p).await;
    let usage = papote_core::provider::Usage {
        input_tokens: 20,
        output_tokens: 60,
        cache_read_tokens: 1000,
        cache_write_tokens: 300,
    };
    assert_eq!(
        out,
        vec![
            // Known at `message_start`; the whole usage again once the output count is.
            ProviderEvent::Usage(papote_core::provider::Usage {
                output_tokens: 1,
                ..usage
            }),
            ProviderEvent::ThinkingDelta("Two files.".into()),
            ProviderEvent::ThinkingSignature("sig".into()),
            ProviderEvent::ToolCall {
                id: "toolu_a".into(),
                name: "files__read".into(),
                input: json!({ "path": "a" }),
            },
            ProviderEvent::ToolCall {
                id: "toolu_b".into(),
                name: "files__read".into(),
                input: json!({ "path": "b" }),
            },
            ProviderEvent::Usage(usage),
            ProviderEvent::Finished("tool_use".into()),
        ]
    );
    // Sonnet 5.5: $2 in, $10 out, cache reads at 5 %, writes at 125 %: 40 + 600 + 100 + 750.
    assert_eq!(p.price("claude-sonnet-5-5").cost_micros(&usage), 1490);
}

#[tokio::test]
async fn a_stream_that_fails_midway_still_reports_its_usage() {
    let failing = [
        json!({"type":"message_start","message":{"usage":{"input_tokens":900,"output_tokens":1}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}),
        json!({"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}),
    ];
    let (url, _) = serve(vec![ok_sse(&failing)]).await;
    let p = provider(url);
    let mut stream = p.stream(&request()).await.unwrap();
    let mut seen = Vec::new();
    while let Some(item) = stream.next_event().await {
        seen.push(item);
    }
    let usage = seen.iter().find_map(|i| match i {
        Ok(ProviderEvent::Usage(u)) => Some(u.input_tokens),
        _ => None,
    });
    assert_eq!(usage, Some(900), "the input already read is counted");
    assert!(
        matches!(seen.last(), Some(Err(_))),
        "then the failure: {seen:?}"
    );
}

#[tokio::test]
async fn a_stream_dropped_midway_has_already_reported_its_input() {
    // The answer starts, then the server holds the connection: the person stops the call.
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
    let start =
        json!({"type":"message_start","message":{"usage":{"input_tokens":900,"output_tokens":1}}});
    let wire = format!("{head}event: message_start\ndata: {start}\n\n");
    let (url, holding) = serve_then_hold(wire).await;
    let p = provider(url);
    let mut stream = p.stream(&request()).await.unwrap();
    let first = stream.next_event().await.unwrap().unwrap();
    let ProviderEvent::Usage(u) = first else {
        panic!("usage first: {first:?}")
    };
    assert_eq!((u.input_tokens, u.output_tokens), (900, 1));
    assert!(
        p.price("claude-sonnet-5-5").cost_micros(&u) > 0,
        "a stopped call is not free"
    );
    drop(stream);
    holding.abort();
}

/// A server that sends `wire`, then keeps the connection open without sending more.
async fn serve_then_hold(wire: String) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let _ = read_request(&mut socket).await;
        socket.write_all(wire.as_bytes()).await.unwrap();
        std::future::pending::<()>().await;
    });
    (url, task)
}

fn stream_error(result: Result<Box<dyn EventStream>, ProviderError>) -> ProviderError {
    match result {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    }
}

#[tokio::test]
async fn retries_an_overload_then_reports_rate_limits_with_their_wait() {
    let busy = http(
        "529 Overloaded",
        "",
        r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
    );
    let limited = http(
        "429 Too Many Requests",
        "retry-after: 30\r\nrequest-id: req_011abc\r\n",
        &format!(
            r#"{{"type":"error","error":{{"type":"rate_limit_error","message":"slow down {KEY}"}}}}"#
        ),
    );
    let (url, seen) = serve(vec![busy, limited]).await;
    let err = stream_error(provider(url).stream(&request()).await);
    assert_eq!(seen.lock().unwrap().len(), 2, "the 529 was retried once");
    assert_eq!(err.kind, ProviderErrorKind::RateLimit);
    assert_eq!(err.retry_after_seconds, Some(30));
    assert!(err.message.contains("req_011abc"), "{}", err.message);
    assert!(
        !err.message.contains(KEY),
        "the key is scrubbed from error text"
    );
}

#[tokio::test]
async fn a_rate_limit_is_waited_out_as_asked_then_streams() {
    let limited = http(
        "429 Too Many Requests",
        "retry-after-ms: 300\r\nretry-after: 1\r\n",
        r#"{"type":"error","error":{"type":"rate_limit_error","message":"slow"}}"#,
    );
    let (url, seen) = serve(vec![limited, ok_sse(&hello())]).await;
    let started = Instant::now();
    let out = events(&provider(url)).await;
    assert_eq!(text_of(&out), "Hello");
    assert_eq!(seen.lock().unwrap().len(), 2);
    assert!(
        started.elapsed() >= Duration::from_millis(300),
        "the wait asked, not the 10 ms backoff"
    );
}

#[tokio::test]
async fn the_api_saying_not_to_retry_is_obeyed() {
    let busy = http("529 Overloaded", "x-should-retry: false\r\n", "{}");
    let (url, seen) = serve(vec![busy.clone(), busy]).await;
    let err = stream_error(provider(url).stream(&request()).await);
    assert_eq!(err.kind, ProviderErrorKind::Unavailable);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_missing_key_is_an_authentication_failure_without_a_call() {
    let p = with_key("http://127.0.0.1:9".into(), KeySource::env_only(None));
    let err = stream_error(p.stream(&request()).await);
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert!(err.message.contains("ANTHROPIC_API_KEY"), "{}", err.message);
    let err = p.refresh_models().await.unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
}

#[tokio::test]
async fn the_key_saved_in_papote_is_sent_before_the_variable() {
    let store = Arc::new(MemorySecretStore::new(true));
    let at = papote_provider_anthropic::key::secret_key().unwrap();
    store
        .put(&at, Some(&SecretText::new("stored-test-key")))
        .await
        .unwrap();
    let keys = KeySource::new(Some(store.clone()), Some(SecretText::new(KEY)));
    let (url, seen) = serve(vec![ok_sse(&hello()), ok_sse(&hello())]).await;
    let p = with_key(url, keys);
    events(&p).await;
    store.put(&at, None).await.unwrap();
    events(&p).await;
    let seen = seen.lock().unwrap();
    assert!(
        seen[0]
            .to_lowercase()
            .contains("x-api-key: stored-test-key")
    );
    assert!(
        seen[1]
            .to_lowercase()
            .contains(&format!("x-api-key: {KEY}")),
        "cleared: the variable's"
    );
}

fn models_page(data: Value, more: Option<&str>) -> String {
    let body = json!({
        "data": data,
        "has_more": more.is_some(),
        "first_id": null,
        "last_id": more,
    });
    http(
        "200 OK",
        "content-type: application/json\r\n",
        &body.to_string(),
    )
}

#[tokio::test]
async fn the_models_are_those_the_api_lists_every_page_and_map_the_tiers() {
    let first = models_page(
        json!([
            { "type": "model", "id": "claude-fable-5-2", "display_name": "Claude Fable 5.2" },
            { "type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5" },
        ]),
        Some("claude-opus-5-5"),
    );
    let second = models_page(
        json!([
            { "type": "model", "id": "claude-sonnet-5-5", "display_name": "Claude Sonnet 5.5" },
            { "type": "model", "id": "claude-haiku-5-5", "display_name": "Claude Haiku 5.5",
              "capabilities": { "effort": { "supported": false } } },
        ]),
        None,
    );
    let (url, seen) = serve(vec![first, second]).await;
    let p = provider(url);
    // Reading `p.models()` now would start the ask in the background: the free function gives
    // Papote's list, offered until the API answered.
    assert_eq!(papote_provider_anthropic::models().len(), 3);

    assert_eq!(p.refresh_models().await.unwrap(), 4);
    let models = p.models();
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "claude-fable-5-2",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
            "claude-haiku-5-5"
        ]
    );
    assert_eq!(models[3].label, "Claude Haiku 5.5");
    assert!(!models[3].takes_effort);
    assert_eq!(
        suggested_model(&models, Tier::Fast).as_deref(),
        Some("claude-haiku-5-5")
    );
    assert_eq!(
        suggested_model(&models, Tier::Balanced).as_deref(),
        Some("claude-sonnet-5-5")
    );
    assert_eq!(
        suggested_model(&models, Tier::Best).as_deref(),
        Some("claude-opus-5-5")
    );
    // A listed haiku is charged its own rate; only a model known nowhere gets the dearest
    // rates, so a cap never undercounts it.
    assert_eq!(p.price("claude-haiku-5-5").output, 0.5);
    let unknown = p.price("claude-haiku-5-0");
    assert_eq!(unknown, papote_provider_anthropic::prices().fallback);
    assert!(unknown.output > p.price("claude-fable-5-2").output);

    let seen = seen.lock().unwrap();
    let line = |i: usize| seen[i].lines().next().unwrap_or_default().to_owned();
    assert_eq!(line(0), "GET /v1/models?limit=1000 HTTP/1.1");
    assert_eq!(
        line(1),
        "GET /v1/models?limit=1000&after_id=claude-opus-5-5 HTTP/1.1"
    );
    assert!(
        seen[0]
            .to_lowercase()
            .contains(&format!("x-api-key: {KEY}"))
    );
}

#[tokio::test]
async fn reading_the_models_asks_the_api_in_the_background_once() {
    let page = models_page(
        json!([{ "type": "model", "id": "claude-haiku-5-0", "display_name": "Haiku 5" }]),
        None,
    );
    let (url, seen) = serve(vec![page]).await;
    let p = provider(url);
    assert_eq!(p.models().len(), 3, "Papote's list while the API is asked");
    assert_eq!(p.models().len(), 3, "one ask at a time");
    let listed = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let ids: Vec<String> = p.models().into_iter().map(|m| m.id).collect();
            if ids == ["claude-haiku-5-0"] {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(listed.is_ok(), "the API's list is offered once it answered");
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "fresh for an hour: asked once"
    );
}

#[tokio::test]
async fn a_model_list_that_fails_keeps_the_models_offered() {
    let refused = http(
        "401 Unauthorized",
        "",
        &format!(
            r#"{{"type":"error","error":{{"type":"authentication_error","message":"bad {KEY}"}}}}"#
        ),
    );
    let (url, _) = serve(vec![refused, http("200 OK", "", "not json")]).await;
    let p = provider(url);
    let err = p.refresh_models().await.unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert!(!err.message.contains(KEY));
    assert!(p.refresh_models().await.is_err());
    assert_eq!(p.models().len(), 3);
}

#[tokio::test]
async fn dropping_the_stream_closes_the_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (closed_tx, closed) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        read_request(&mut sock).await;
        let head =
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
        sock.write_all(head.as_bytes()).await.unwrap();
        let first = json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}});
        sock.write_all(format!("data: {first}\n\n").as_bytes())
            .await
            .unwrap();
        // Keeps the answer going until the client is gone.
        let ping = b"event: ping\ndata: {\"type\":\"ping\"}\n\n";
        let gone = loop {
            tokio::time::sleep(Duration::from_millis(20)).await;
            if sock.write_all(ping).await.is_err() || sock.flush().await.is_err() {
                break true;
            }
        };
        let _ = closed_tx.send(gone);
    });
    let p = provider(url);
    let mut stream = p.stream(&request()).await.unwrap();
    let first = stream.next_event().await.unwrap().unwrap();
    assert_eq!(first, ProviderEvent::TextDelta("Hi".into()));
    drop(stream);
    let gone = tokio::time::timeout(Duration::from_secs(10), closed).await;
    assert_eq!(
        gone.ok().and_then(Result::ok),
        Some(true),
        "the API saw the turn stop"
    );
}

#[tokio::test]
async fn a_call_dropped_while_waiting_to_retry_sends_nothing_more() {
    let limited = http("429 Too Many Requests", "retry-after: 30\r\n", "{}");
    let (url, seen) = serve(vec![limited, ok_sse(&hello())]).await;
    // max_retries 2 with the default base: the 30 s wait is under the one-minute cap.
    let p =
        papote_provider_anthropic::provider(KeySource::env_only(Some(KEY.into())), &url).unwrap();
    let asked = request();
    let call = p.stream(&asked);
    assert!(
        tokio::time::timeout(Duration::from_millis(500), call)
            .await
            .is_err(),
        "still waiting the 30 s asked"
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(seen.lock().unwrap().len(), 1, "stopped: no second call");
}
