//! The three layers together against a local HTTP server on 127.0.0.1 playing the API.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{
    LayeredProvider, ModelRequest, Provider, ProviderErrorKind, ProviderEvent,
};
use papote_core::time::Timestamp;
use papote_provider_anthropic::{
    AnthropicNetwork, AnthropicParsing, AnthropicPresentation, NetworkConfig, prices,
};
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
    (format!("http://{addr}"), seen)
}

fn provider(base_url: String) -> impl Provider {
    let network = AnthropicNetwork::new(NetworkConfig {
        base_url,
        api_key: Some(KEY.into()),
        stored_key: None,
        max_retries: 1,
        first_backoff: Duration::from_millis(10),
    })
    .unwrap();
    LayeredProvider::new(
        "anthropic",
        prices(),
        AnthropicPresentation,
        network,
        AnthropicParsing,
    )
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

#[tokio::test]
async fn streams_text_from_sse() {
    let sse = [
        r#"{"type":"message_start","message":{"usage":{"input_tokens":5,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"lo"}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}"#,
        r#"{"type":"message_stop"}"#,
    ]
    .iter()
    .map(|d| format!("event: x\ndata: {d}\n\n"))
    .collect::<String>();
    let (url, seen) = serve(vec![http(
        "200 OK",
        "content-type: text/event-stream\r\n",
        &sse,
    )])
    .await;
    let p = provider(url);
    let mut stream = p.stream(&request()).await.unwrap();
    let mut text = String::new();
    let mut finished = false;
    while let Some(item) = stream.next_event().await {
        match item.unwrap() {
            ProviderEvent::TextDelta(t) => text.push_str(&t),
            ProviderEvent::Finished(_) => finished = true,
            _ => {}
        }
    }
    assert_eq!(text, "Hello");
    assert!(finished);
    let raw = seen.lock().unwrap()[0].to_lowercase();
    assert!(raw.starts_with("post /v1/messages"));
    assert!(raw.contains(&format!("x-api-key: {KEY}")));
    assert!(raw.contains("anthropic-version: 2023-06-01"));
    assert!(raw.contains("\"stream\":true"));
}

#[tokio::test]
async fn a_stream_that_fails_midway_still_reports_its_usage() {
    let sse = [
        r#"{"type":"message_start","message":{"usage":{"input_tokens":900,"output_tokens":1}}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}"#,
        r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
    ]
    .iter()
    .map(|d| format!("event: x\ndata: {d}\n\n"))
    .collect::<String>();
    let (url, _) = serve(vec![http(
        "200 OK",
        "content-type: text/event-stream\r\n",
        &sse,
    )])
    .await;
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
async fn retries_an_overload_then_reports_rate_limits_with_their_wait() {
    let busy = http(
        "529 Overloaded",
        "",
        r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
    );
    let limited = http(
        "429 Too Many Requests",
        "retry-after: 30\r\n",
        &format!(
            r#"{{"type":"error","error":{{"type":"rate_limit_error","message":"slow down {KEY}"}}}}"#
        ),
    );
    let (url, seen) = serve(vec![busy, limited]).await;
    let err = match provider(url).stream(&request()).await {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    };
    assert_eq!(seen.lock().unwrap().len(), 2, "the 529 was retried once");
    assert_eq!(err.kind, ProviderErrorKind::RateLimit);
    assert_eq!(err.retry_after_seconds, Some(30));
    assert!(
        !err.message.contains(KEY),
        "the key is scrubbed from error text"
    );
}

#[tokio::test]
async fn a_missing_key_is_an_authentication_failure_without_a_call() {
    let network = AnthropicNetwork::new(NetworkConfig {
        base_url: "http://127.0.0.1:9".into(),
        api_key: None,
        stored_key: None,
        max_retries: 0,
        first_backoff: Duration::from_millis(1),
    })
    .unwrap();
    let p = LayeredProvider::new(
        "anthropic",
        prices(),
        AnthropicPresentation,
        network,
        AnthropicParsing,
    );
    let err = match p.stream(&request()).await {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    };
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert!(err.message.contains("Settings"), "{err}");
}

/// A key saved in Papote, as the server's secret store gives it.
struct Saved(&'static str);

#[async_trait::async_trait]
impl papote_core::provider::StoredKey for Saved {
    async fn read(&self) -> Result<Option<String>, papote_core::provider::ProviderError> {
        Ok(Some(self.0.to_owned()))
    }
}

#[tokio::test]
async fn without_the_variable_the_saved_key_is_sent_and_scrubbed() {
    const SAVED: &str = "saved-key-not-a-secret";
    let refused = http(
        "401 Unauthorized",
        "",
        &format!(
            r#"{{"type":"error","error":{{"type":"authentication_error","message":"bad {SAVED}"}}}}"#
        ),
    );
    let (url, seen) = serve(vec![refused]).await;
    let p = papote_provider_anthropic::provider_with_saved_key(
        None,
        Some(Arc::new(Saved(SAVED))),
        &url,
    )
    .unwrap();
    let err = match p.stream(&request()).await {
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    };
    assert_eq!(err.kind, ProviderErrorKind::Authentication);
    assert!(!err.message.contains(SAVED), "{err}");
    let raw = seen.lock().unwrap()[0].to_lowercase();
    assert!(raw.contains(&format!("x-api-key: {SAVED}")), "{raw}");
}
