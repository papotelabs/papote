use super::*;
use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, Provider, ProviderEvent};
use papote_core::time::Timestamp;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn names(of: &[&str]) -> Vec<String> {
    of.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn the_models_are_the_names_ollama_listed_each_once_with_no_invented_one() {
    let offered = models_from_names(&names(&[
        "llama3.3:70b",
        " ",
        "qwen3-coder:30b",
        "llama3.3:70b",
    ]));
    let ids: Vec<&str> = offered.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["llama3.3:70b", "qwen3-coder:30b"]);
    assert_eq!(offered[0].label, "llama3.3:70b");
    assert!(models_from_names(&[]).is_empty());
}

#[test]
fn every_model_is_free() {
    let table = prices();
    assert_eq!(table.price("llama3.3:70b"), FREE);
    assert_eq!(table.price("never-listed"), FREE);
}

#[test]
fn the_provider_offers_what_it_was_given_and_needs_no_key() -> Result<(), ProviderError> {
    let listed = models_from_names(&names(&["llama3.3:70b"]));
    let p = provider(DEFAULT_BASE_URL, listed.clone())?;
    assert_eq!((p.name(), p.label()), ("ollama", "Ollama"));
    assert_eq!(p.models(), listed);
    assert!(!network(DEFAULT_BASE_URL)?.config().key_required);
    assert!(p.tier_defaults().is_empty(), "no default model per tier");
    Ok(())
}

/// Serves one answer on 127.0.0.1 and returns its `/v1` URL and the request received.
async fn serve_once(body: String) -> (String, Arc<Mutex<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}/v1", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(String::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        let Ok((mut sock, _)) = listener.accept().await else {
            return;
        };
        let mut request = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let n = sock.read(&mut chunk).await.unwrap_or(0);
            request.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&request).into_owned();
            let whole = text.split_once("\r\n\r\n").is_some_and(|(head, rest)| {
                let len = head
                    .to_lowercase()
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("content-length:")
                            .map(|v| v.trim().parse().ok())
                    })
                    .flatten()
                    .unwrap_or(0usize);
                rest.len() >= len
            });
            if n == 0 || whole {
                break;
            }
        }
        *log.lock().expect("log") = String::from_utf8_lossy(&request).into_owned();
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        let _ = sock.write_all(head.as_bytes()).await;
        let _ = sock.write_all(body.as_bytes()).await;
        let _ = sock.shutdown().await;
    });
    (url, seen)
}

fn request() -> ModelRequest {
    ModelRequest {
        model: "llama3.3:70b".into(),
        system: "Be brief.".into(),
        messages: vec![Message {
            id: MessageId::parse(&format!("m_{:026}", 1)).expect("id"),
            conversation_id: ConversationId::parse(&format!("c_{:026}", 1)).expect("id"),
            turn_id: RunId::parse(&format!("r_{:026}", 1)).expect("id"),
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

fn frame(delta: Value, finish: Value) -> String {
    let chunk = json!({"choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
    format!("data: {chunk}\n\n")
}

#[tokio::test]
async fn a_run_streams_text_and_a_tool_call_with_no_authorization_header() {
    let body = [
        frame(json!({"role": "assistant", "content": "Reading."}), Value::Null),
        frame(
            json!({"tool_calls": [{"index": 0, "id": "call_1", "type": "function",
                "function": {"name": "files__read", "arguments": "{\"path\":"}}]}),
            Value::Null,
        ),
        frame(
            json!({"tool_calls": [{"index": 0, "function": {"arguments": "\"a.rs\"}"}}]}),
            Value::Null,
        ),
        frame(json!({}), json!("tool_calls")),
        format!(
            "data: {}\n\n",
            json!({"choices": [], "usage": {"prompt_tokens": 9, "completion_tokens": 4, "total_tokens": 13}})
        ),
        "data: [DONE]\n\n".to_owned(),
    ]
    .concat();
    let (url, seen) = serve_once(body).await;
    let p = provider(&url, models_from_names(&names(&["llama3.3:70b"]))).expect("provider");
    let events = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let mut stream = p.stream(&request()).await.expect("stream opens");
        let mut events = Vec::new();
        while let Some(event) = stream.next_event().await {
            events.push(event.expect("no error"));
        }
        events
    })
    .await
    .expect("the stream hung");
    let text: String = events
        .iter()
        .filter_map(|e| match e {
            ProviderEvent::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Reading.");
    assert!(
        events.contains(&ProviderEvent::ToolCall {
            id: "call_1".into(),
            name: "files__read".into(),
            input: json!({"path": "a.rs"}),
        }),
        "{events:?}"
    );
    assert_eq!(
        events.last(),
        Some(&ProviderEvent::Finished("tool_calls".into()))
    );
    let raw = seen.lock().expect("log").to_lowercase();
    assert!(raw.starts_with("post /v1/chat/completions "), "{raw}");
    assert!(!raw.contains("authorization"), "{raw}");
    assert!(raw.contains("\"model\":\"llama3.3:70b\""), "{raw}");
    assert!(raw.contains("\"include_usage\":true"), "{raw}");
}
