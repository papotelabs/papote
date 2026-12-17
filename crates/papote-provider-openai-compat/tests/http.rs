//! The three layers together against a local HTTP server on 127.0.0.1 playing the API.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, Provider, ProviderErrorKind, ProviderEvent};
use papote_core::time::Timestamp;
use papote_provider_openai_compat::{CompatProvider, openai};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const KEY: &str = "test-key-not-a-secret";

/// Serves each canned response once, in order, and records the requests' raw text.
async fn serve(responses: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        for response in responses {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            // Read headers, then the body by Content-Length.
            loop {
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                if let Some(end) = text.find("\r\n\r\n") {
                    let len = text
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if buf.len() >= end + 4 + len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buf).to_string());
            sock.write_all(response.as_bytes()).await.unwrap();
            sock.shutdown().await.unwrap();
        }
    });
    (format!("http://{addr}/v1"), seen)
}

fn provider(base_url: &str, key: Option<&str>) -> CompatProvider {
    let mut config = openai::config(key.map(str::to_owned), base_url);
    config.network.max_retries = 1;
    config.network.first_backoff = Duration::from_millis(10);
    CompatProvider::new(config).unwrap()
}

fn request() -> ModelRequest {
    ModelRequest {
        model: "gpt-5.1".into(),
        system: "Be brief.".into(),
        messages: vec![Message {
            id: MessageId::parse(&format!("m_{:026}", 1)).unwrap(),
            conversation_id: ConversationId::parse(&format!("c_{:026}", 1)).unwrap(),
            turn_id: RunId::parse(&format!("r_{:026}", 1)).unwrap(),
            role: Role::User,
            status: MessageStatus::Complete,
            created_at: Timestamp(0),
            blocks: vec![Block::Text { text: "Hi".into() }],
        }],
        tools: vec![],
        max_tokens: 64,
        effort: None,
        attachments: Default::default(),
    }
}

fn http(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn sse(chunks: &[&str]) -> String {
    chunks
        .iter()
        .map(|d| format!("data: {d}\n\n"))
        .chain(std::iter::once("data: [DONE]\n\n".to_owned()))
        .collect()
}

#[tokio::test]
async fn streams_text_and_a_tool_call_from_sse() {
    let body = sse(&[
        r#"{"choices":[{"index":0,"delta":{"role":"assistant","content":"Hel"},"finish_reason":null}]}"#,
        r#"{"choices":[{"index":0,"delta":{"content":"lo"},"finish_reason":null}]}"#,
        r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_9","type":"function","function":{"name":"papote__ask","arguments":"{\"q\""}}]},"finish_reason":null}]}"#,
        r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":":1}"}}]},"finish_reason":null}]}"#,
        r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        r#"{"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#,
    ]);
    let (url, seen) = serve(vec![http(
        "200 OK",
        "content-type: text/event-stream\r\n",
        &body,
    )])
    .await;
    let p = provider(&url, Some(KEY));
    let mut stream = p.stream(&request()).await.unwrap();
    let mut text = String::new();
    let mut events = Vec::new();
    while let Some(item) = stream.next_event().await {
        match item.unwrap() {
            ProviderEvent::TextDelta(t) => text.push_str(&t),
            other => events.push(other),
        }
    }
    assert_eq!(text, "Hello");
    assert_eq!(
        events[0],
        ProviderEvent::ToolCall {
            id: "call_9".into(),
            name: "papote__ask".into(),
            input: serde_json::json!({ "q": 1 }),
        }
    );
    assert!(matches!(events[1], ProviderEvent::Usage(u) if u.input_tokens == 5));
    assert_eq!(events[2], ProviderEvent::Finished("tool_calls".into()));
    let raw = seen.lock().unwrap()[0].clone();
    let lower = raw.to_lowercase();
    assert!(lower.starts_with("post /v1/chat/completions"), "{raw}");
    assert!(lower.contains(&format!("authorization: bearer {KEY}")));
    assert!(raw.contains("\"stream\":true"));
    assert!(raw.contains("\"max_completion_tokens\":64"));
}

#[tokio::test]
async fn retries_an_overload_then_reports_rate_limits_with_their_wait() {
    let busy = http(
        "503 Service Unavailable",
        "",
        r#"{"error":{"type":"server_error","message":"busy"}}"#,
    );
    let limited = http(
        "429 Too Many Requests",
        "retry-after: 30\r\n",
        &format!(
            r#"{{"error":{{"type":"requests","code":"rate_limit_exceeded","message":"slow down {KEY}"}}}}"#
        ),
    );
    let (url, seen) = serve(vec![busy, limited]).await;
    let err = match provider(&url, Some(KEY)).stream(&request()).await {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    };
    assert_eq!(seen.lock().unwrap().len(), 2, "the 503 was retried once");
    assert_eq!(err.kind, ProviderErrorKind::RateLimit);
    assert_eq!(err.retry_after_seconds, Some(30));
    assert!(!err.message.contains(KEY), "the key is scrubbed: {err}");
}

#[tokio::test]
async fn a_redirect_is_not_followed_and_fails_clearly() {
    // Where the redirect points: it must never be asked.
    let (elsewhere, asked) = serve(vec![http("200 OK", "", "{}")]).await;
    let moved = |code: &str| {
        let location = format!("location: {elsewhere}/chat/completions\r\n");
        http(code, &location, "")
    };
    let (url, seen) = serve(vec![moved("307 Temporary Redirect"), moved("302 Found")]).await;
    let p = provider(&url, Some(KEY));
    let err = match p.stream(&request()).await {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    };
    assert_eq!(err.kind, ProviderErrorKind::Other);
    assert!(err.message.contains("redirect (307)"), "{err}");
    let err = p.refresh_models().await.unwrap_err();
    assert!(err.message.contains("redirect (302)"), "{err}");
    assert_eq!(seen.lock().unwrap().len(), 2);
    assert!(
        asked.lock().unwrap().is_empty(),
        "the key went nowhere else"
    );
}

#[tokio::test]
async fn a_missing_key_is_an_authentication_failure_without_a_call() {
    let p = provider("http://127.0.0.1:9/v1", None);
    let err = match p.stream(&request()).await {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    };
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert!(err.message.contains("OPENAI_API_KEY"), "{err}");
    let err = p.refresh_models().await.unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
}

#[tokio::test]
async fn the_model_list_adds_the_chat_models_it_names() {
    let list = r#"{"object":"list","data":[
        {"id":"gpt-5.1","object":"model"},{"id":"gpt-6","object":"model"},
        {"id":"text-embedding-3-small"},{"id":"whisper-1"},{"id":"o9-mini"}]}"#;
    let (url, seen) = serve(vec![
        http("200 OK", "content-type: application/json\r\n", list),
        http(
            "401 Unauthorized",
            "",
            &format!(r#"{{"error":{{"code":"invalid_api_key","message":"Incorrect API key provided: {KEY}"}}}}"#),
        ),
    ])
    .await;
    let p = provider(&url, Some(KEY));
    let before = p.models().len();
    assert_eq!(p.refresh_models().await.unwrap(), before + 2);
    let ids: Vec<String> = p.models().into_iter().map(|m| m.id).collect();
    assert_eq!(&ids[before..], ["gpt-6", "o9-mini"]);
    assert_eq!(
        p.price("gpt-6"),
        openai::FALLBACK,
        "an unknown model is priced high"
    );
    let raw = seen.lock().unwrap()[0].to_lowercase();
    assert!(raw.starts_with("get /v1/models"), "{raw}");
    assert!(raw.contains(&format!("authorization: bearer {KEY}")));

    // A refused list keeps the models offered and says why, without the key.
    let err = p.refresh_models().await.unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert!(!err.message.contains(KEY), "{err}");
    assert_eq!(p.models().len(), before + 2);
}
