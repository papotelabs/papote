//! A local stand-in of an OpenAI-compatible service on 127.0.0.1, and the request and
//! provider the tests share.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{
    ModelPrice, ModelRequest, PriceTable, Provider, ProviderError, ProviderEvent,
};
use papote_core::time::Timestamp;
use papote_provider_openai_compat::{CompatConfig, CompatNetwork, CompatProvider, provider};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const KEY: &str = "sk-test-compat-0000";

/// The requests a server received, each as its raw text.
pub type Seen = Arc<Mutex<Vec<String>>>;

/// Serves each response once, in order, each written in `pieces` writes. Returns the base URL
/// (`http://127.0.0.1:<port>/v1`) and the requests received.
pub async fn serve(responses: Vec<Vec<u8>>, pieces: usize) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen: Seen = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        for response in responses {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let request = read_request(&mut sock).await;
            log.lock().unwrap().push(request);
            write_in_pieces(&mut sock, &response, pieces).await;
            let _ = sock.shutdown().await;
        }
    });
    (format!("http://{addr}/v1"), seen)
}

/// Reads one request: its headers and the body they announce, or until the client stops.
pub async fn read_request(sock: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = sock.read(&mut chunk).await.unwrap_or(0);
        buf.extend_from_slice(&chunk[..n]);
        if n == 0 || is_whole(&buf) {
            return String::from_utf8_lossy(&buf).into_owned();
        }
    }
}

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

async fn write_in_pieces(sock: &mut TcpStream, response: &[u8], pieces: usize) {
    let size = response.len().div_ceil(pieces.max(1)).max(1);
    for part in response.chunks(size) {
        if sock.write_all(part).await.is_err() {
            return;
        }
        let _ = sock.flush().await;
    }
}

/// A whole HTTP/1.1 response.
pub fn http(status: &str, headers: &str, body: &str) -> Vec<u8> {
    http_bytes(status, headers, body.as_bytes())
}

pub fn http_bytes(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// A 200 streaming `body`.
pub fn ok_sse(body: &str) -> Vec<u8> {
    http("200 OK", "content-type: text/event-stream\r\n", body)
}

/// An SSE body of these chunks, each `data: <json>`, without the closing `[DONE]`.
pub fn sse(chunks: &[Value]) -> String {
    chunks.iter().map(|c| format!("data: {c}\n\n")).collect()
}

/// The closing frame.
pub const DONE: &str = "data: [DONE]\n\n";

/// A chunk carrying `delta` in its one choice.
pub fn delta(d: Value) -> Value {
    serde_json::json!({"id": "chatcmpl-1", "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": d, "finish_reason": null}]})
}

/// A chunk of text.
pub fn text(t: &str) -> Value {
    delta(serde_json::json!({"content": t}))
}

/// The chunk that says why the answer ended.
pub fn finish(reason: &str) -> Value {
    serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": reason}]})
}

pub fn config(base_url: String) -> CompatConfig {
    let mut config = CompatConfig::new(base_url, Some(KEY.into()));
    config.max_retries = 1;
    config.first_backoff = Duration::from_millis(5);
    config
}

pub fn provider_at(base_url: String) -> CompatProvider {
    provider_with(config(base_url))
}

pub fn provider_with(config: CompatConfig) -> CompatProvider {
    let price = ModelPrice {
        input: 1.0,
        output: 2.0,
        cache_read: 0.1,
        cache_write: 1.0,
    };
    let prices = PriceTable {
        models: vec![("model-a".into(), price)],
        fallback: price,
    };
    provider(
        "compat",
        "Compat",
        prices,
        Vec::new(),
        CompatNetwork::new(config).unwrap(),
    )
}

pub fn request() -> ModelRequest {
    ModelRequest {
        model: "model-a".into(),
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

/// Everything the stream yields, the error (if any) last. Fails on a hang.
pub async fn drain(p: &impl Provider) -> (Vec<ProviderEvent>, Option<ProviderError>) {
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

pub fn texts(events: &[ProviderEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

/// The JSON body of a raw request.
pub fn body_of(raw: &str) -> Value {
    let body = raw
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or_default();
    serde_json::from_str(body).unwrap()
}
