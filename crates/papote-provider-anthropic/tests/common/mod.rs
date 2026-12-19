//! A local stand-in of the API on 127.0.0.1, and the provider pointed at it.

use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, Provider, ProviderEvent};
use papote_core::time::Timestamp;
use papote_provider_anthropic::{AnthropicNetwork, AnthropicProvider, KeySource, NetworkConfig};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The key the tests send; never a real one.
pub const KEY: &str = "test-key-not-a-secret";

/// Reads one request: its headers, then its body by `content-length`.
pub async fn read_request(sock: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = sock.read(&mut chunk).await.unwrap_or(0);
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
                return text;
            }
        }
        if n == 0 {
            return text;
        }
    }
}

/// Serves each canned response once, in order, and records the requests' raw text.
pub async fn serve(responses: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        for response in responses {
            let (mut sock, _) = listener.accept().await.unwrap();
            let request = read_request(&mut sock).await;
            log.lock().unwrap().push(request);
            sock.write_all(response.as_bytes()).await.unwrap();
            sock.shutdown().await.unwrap();
        }
    });
    (format!("http://{addr}"), seen)
}

/// The provider at `base_url`, one retry after 10 ms, its key read from `key`.
pub fn with_key(base_url: String, key: KeySource) -> AnthropicProvider {
    let network = AnthropicNetwork::new(NetworkConfig {
        base_url,
        key,
        max_retries: 1,
        first_backoff: Duration::from_millis(10),
    })
    .unwrap();
    AnthropicProvider::new(network)
}

/// The provider at `base_url` with [`KEY`].
pub fn provider(base_url: String) -> AnthropicProvider {
    with_key(base_url, KeySource::env_only(Some(KEY.into())))
}

/// A one-line question to Sonnet 5.5.
pub fn request() -> ModelRequest {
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

/// A whole HTTP/1.1 response that closes its connection.
pub fn http(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A `200` streaming these events.
pub fn ok_sse(events: &[Value]) -> String {
    let body: String = events
        .iter()
        .map(|d| format!("event: x\ndata: {d}\n\n"))
        .collect();
    http("200 OK", "content-type: text/event-stream\r\n", &body)
}

/// An answer saying `Hello` in two parts.
pub fn hello() -> Vec<Value> {
    vec![
        json!({"type":"message_start","message":{"usage":{"input_tokens":5,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"lo"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}),
        json!({"type":"message_stop"}),
    ]
}

/// Every event of one call of [`request`], failing on an error.
pub async fn events(p: &impl Provider) -> Vec<ProviderEvent> {
    let mut stream = p.stream(&request()).await.unwrap();
    let mut out = Vec::new();
    while let Some(item) = stream.next_event().await {
        out.push(item.unwrap());
    }
    out
}

/// The text the events give.
pub fn text_of(events: &[ProviderEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}
