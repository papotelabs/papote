use super::*;
use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, Provider, ProviderErrorKind, ProviderEvent};
use papote_core::time::Timestamp;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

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
fn the_provider_offers_what_it_was_given() -> Result<(), ProviderError> {
    let listed = models_from_names(&names(&["llama3.3:70b"]));
    let p = provider(DEFAULT_BASE_URL, listed.clone())?;
    assert_eq!((p.name(), p.label()), ("ollama", "Ollama"));
    assert_eq!(p.models(), listed);
    assert!(p.tier_defaults().is_empty(), "no default model per tier");
    Ok(())
}

#[test]
fn an_address_ending_in_v1_is_read_as_the_server_s() {
    assert_eq!(
        server_root("http://127.0.0.1:11434/v1"),
        "http://127.0.0.1:11434"
    );
    assert_eq!(
        server_root("http://127.0.0.1:11434/v1/"),
        "http://127.0.0.1:11434"
    );
    assert_eq!(
        server_root("http://127.0.0.1:11434/"),
        "http://127.0.0.1:11434"
    );
    assert_eq!(server_root("http://h:1/ollama"), "http://h:1/ollama");
}

/// One request a fake Ollama received: its first line, headers and body.
#[derive(Debug, Clone)]
struct Seen {
    head: String,
    body: Value,
}

/// A fake Ollama on 127.0.0.1: `/api/show` answers `show` (status and body), each
/// `/api/chat` the next of `chats`. Returns its `/v1` address (as older settings hold it)
/// and the requests received.
async fn fake(show: (u16, Value), chats: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}/v1", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let chats = Arc::new(Mutex::new(VecDeque::from(chats)));
    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let (log, chats, show) = (log.clone(), chats.clone(), show.clone());
            tokio::spawn(async move { answer(sock, log, chats, show).await });
        }
    });
    (url, seen)
}

async fn answer(
    mut sock: TcpStream,
    log: Arc<Mutex<Vec<Seen>>>,
    chats: Arc<Mutex<VecDeque<(u16, String)>>>,
    show: (u16, Value),
) {
    let mut request = Vec::new();
    let mut chunk = [0u8; 65536];
    let (head, body) = loop {
        let n = sock.read(&mut chunk).await.unwrap_or(0);
        request.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&request).into_owned();
        if let Some((head, rest)) = text.split_once("\r\n\r\n") {
            let len = head
                .to_lowercase()
                .lines()
                .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok())
                .unwrap_or(0usize);
            if rest.len() >= len || n == 0 {
                break (head.to_owned(), rest.to_owned());
            }
        }
        if n == 0 {
            return;
        }
    };
    let body: Value = serde_json::from_str(&body).unwrap_or_default();
    log.lock().expect("log").push(Seen {
        head: head.clone(),
        body,
    });
    let (status, text, kind) = if head.starts_with("POST /api/show ") {
        (show.0, show.1.to_string(), "application/json")
    } else {
        let next = chats.lock().expect("chats").pop_front();
        let (status, text) = next.unwrap_or((500, "{\"error\":\"no answer left\"}".into()));
        let kind = if status == 200 {
            "application/x-ndjson"
        } else {
            "application/json"
        };
        (status, text, kind)
    };
    let reply = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
        text.len()
    );
    let _ = sock.write_all(reply.as_bytes()).await;
    let _ = sock.shutdown().await;
}

fn shown(max: u64) -> (u16, Value) {
    let info = json!({ "general.architecture": "qwen3", "qwen3.context_length": max });
    (200, json!({ "model_info": info }))
}

fn msg(n: u8, role: Role, text: &str) -> Message {
    Message::new(
        MessageId::parse(&format!("m_{n:026}")).expect("id"),
        ConversationId::parse(&format!("c_{:026}", 1)).expect("id"),
        RunId::parse(&format!("r_{:026}", 1)).expect("id"),
        role,
        MessageStatus::Complete,
        Timestamp(0),
        vec![Block::Text { text: text.into() }],
    )
}

fn request(system: String) -> ModelRequest {
    ModelRequest {
        model: "qwen3:4b".into(),
        system,
        messages: vec![
            msg(1, Role::User, "The code word is PAPAYA-7."),
            msg(2, Role::Assistant, "Noted."),
            msg(3, Role::User, "What was the code word?"),
        ],
        tools: vec![],
        max_tokens: 64,
        effort: None,
        attachments: Default::default(),
    }
}

fn lines(of: &[Value]) -> String {
    of.iter().map(|l| format!("{l}\n")).collect()
}

fn answered() -> String {
    lines(&[
        json!({ "message": { "role": "assistant", "content": "", "thinking": "Turn 1." }, "done": false }),
        json!({ "message": { "role": "assistant", "content": "PAPAYA-7" }, "done": false }),
        json!({ "message": { "role": "assistant", "content": "", "tool_calls": [
            { "id": "call_1", "function": { "name": "files__read", "arguments": { "path": "a.rs" } } }
        ] }, "done": false }),
        json!({ "done": true, "done_reason": "stop", "prompt_eval_count": 30,
                "prompt_eval_cached_count": 10, "eval_count": 5 }),
    ])
}

async fn run(
    p: &OllamaProvider,
    req: &ModelRequest,
) -> Result<Vec<ProviderEvent>, papote_core::provider::ProviderError> {
    let go = async {
        let mut stream = p.stream(req).await?;
        let mut events = Vec::new();
        while let Some(event) = stream.next_event().await {
            events.push(event?);
        }
        Ok(events)
    };
    tokio::time::timeout(std::time::Duration::from_secs(20), go)
        .await
        .expect("the call hung")
}

fn chats(seen: &Arc<Mutex<Vec<Seen>>>) -> Vec<Seen> {
    let all = seen.lock().expect("log").clone();
    all.into_iter()
        .filter(|s| s.head.starts_with("POST /api/chat "))
        .collect()
}

#[tokio::test]
async fn a_call_sends_the_whole_history_with_a_context_size_and_streams_the_answer() {
    let (url, seen) = fake(shown(262_144), vec![(200, answered())]).await;
    let p = provider(&url, models_from_names(&names(&["qwen3:4b"]))).expect("provider");
    let events = run(&p, &request("Be brief.".into()))
        .await
        .expect("answered");
    assert!(
        matches!(events.first(), Some(ProviderEvent::Usage(u))
            if u.input_tokens > 0 && u.output_tokens == 0),
        "the estimate first: {events:?}"
    );
    assert!(events.contains(&ProviderEvent::ThinkingDelta("Turn 1.".into())));
    assert!(events.contains(&ProviderEvent::TextDelta("PAPAYA-7".into())));
    assert!(events.contains(&ProviderEvent::ToolCall {
        id: "call_1".into(),
        name: "files__read".into(),
        input: json!({ "path": "a.rs" }),
    }));
    let counted = papote_core::provider::Usage {
        input_tokens: 20,
        output_tokens: 5,
        cache_read_tokens: 10,
        cache_write_tokens: 0,
    };
    assert!(
        events.contains(&ProviderEvent::Usage(counted)),
        "{events:?}"
    );
    assert_eq!(events.last(), Some(&ProviderEvent::Finished("stop".into())));
    let all = seen.lock().expect("log").clone();
    assert!(
        all[0].head.starts_with("POST /api/show "),
        "the maximum asked first"
    );
    let sent = chats(&seen);
    assert_eq!(sent.len(), 1);
    let head = sent[0].head.to_lowercase();
    assert!(!head.contains("authorization"), "{head}");
    let body = &sent[0].body;
    assert_eq!(
        body["options"],
        json!({ "num_predict": 64, "num_ctx": 8192 })
    );
    assert_eq!(body["truncate"], false);
    let contents: Vec<&str> = body["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect();
    assert_eq!(
        contents,
        [
            "Be brief.",
            "The code word is PAPAYA-7.",
            "Noted.",
            "What was the code word?"
        ]
    );
}

#[tokio::test]
async fn a_prompt_over_the_model_s_maximum_is_refused_before_it_is_sent() {
    let (url, seen) = fake(shown(4096), vec![(200, answered())]).await;
    let p = provider(&url, Vec::new()).expect("provider");
    let error = run(&p, &request("x".repeat(30_000))).await.unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::ContextFull);
    assert!(
        error.message.contains("4096 tokens qwen3:4b can hold"),
        "{error}"
    );
    assert!(chats(&seen).is_empty(), "nothing sent to be cut");
}

#[tokio::test]
async fn a_size_ollama_finds_too_small_is_sent_again_once_from_its_count_and_kept() {
    let refused = "{\"error\":\"request (20000 tokens) exceeds the available context size (8192 tokens), try increasing it\"}";
    let chats_answers = vec![
        (400, refused.to_owned()),
        (200, answered()),
        (200, answered()),
    ];
    let (url, seen) = fake(shown(262_144), chats_answers).await;
    let p = provider(&url, Vec::new()).expect("provider");
    run(&p, &request("Be brief.".into()))
        .await
        .expect("answered on the second try");
    // A small call after it (a title) keeps the size: the model is not reloaded.
    run(&p, &request(String::new())).await.expect("answered");
    let sizes: Vec<Value> = chats(&seen)
        .iter()
        .map(|s| s.body["options"]["num_ctx"].clone())
        .collect();
    assert_eq!(sizes, [json!(8192), json!(32_768), json!(32_768)]);
    let shows = seen
        .lock()
        .expect("log")
        .iter()
        .filter(|s| s.head.contains("/api/show"))
        .count();
    assert_eq!(shows, 1, "the maximum is asked once per model");
}

#[tokio::test]
async fn a_refusal_at_the_model_s_maximum_is_context_full_with_no_retry() {
    let refused = "{\"error\":\"request (9000 tokens) exceeds the available context size (8192 tokens), try increasing it\"}";
    let (url, seen) = fake(shown(8192), vec![(400, refused.to_owned())]).await;
    let p = provider(&url, Vec::new()).expect("provider");
    let error = run(&p, &request("Be brief.".into())).await.unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::ContextFull);
    assert!(error.message.contains("needs 9064 tokens"), "{error}");
    assert!(!error.message.contains("try increasing"), "{error}");
    assert_eq!(chats(&seen).len(), 1);
}

#[tokio::test]
async fn an_unknown_maximum_leaves_the_size_uncapped_and_ollama_s_own_limit_is_final() {
    // Ollama ran the call with less than asked: that is the model's limit.
    let refused =
        "{\"error\":\"request (70000 tokens) exceeds the available context size (32768 tokens)\"}";
    let (url, seen) = fake(
        (404, json!({ "error": "no" })),
        vec![(400, refused.to_owned())],
    )
    .await;
    let p = provider(&url, Vec::new()).expect("provider");
    let mut req = request("Be brief.".into());
    req.max_tokens = 60_000;
    let error = run(&p, &req).await.unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::ContextFull);
    assert!(error.message.contains("32768 tokens"), "{error}");
    let sent = chats(&seen);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body["options"]["num_ctx"], 65_536);
}

#[tokio::test]
async fn ollama_s_other_errors_keep_their_words() {
    let (url, _) = fake(
        (404, json!({ "error": "model 'qwen3:4b' not found" })),
        vec![(404, "{\"error\":\"model 'qwen3:4b' not found\"}".into())],
    )
    .await;
    let p = provider(&url, Vec::new()).expect("provider");
    let error = run(&p, &request("Be brief.".into())).await.unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Other);
    assert_eq!(error.message, "model 'qwen3:4b' not found");
}

#[tokio::test]
async fn nothing_listening_is_unavailable_and_names_the_address() {
    let closed = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", closed.local_addr().expect("addr"));
    drop(closed);
    let mut network = network(&url).expect("network");
    network.max_retries = 0;
    let p = LayeredProvider::new(
        PROVIDER,
        prices(),
        OllamaPresentation,
        network,
        OllamaParsing,
    );
    let error = match p.stream(&request("Be brief.".into())).await {
        Ok(_) => panic!("nothing listens"),
        Err(e) => e,
    };
    assert_eq!(error.kind, ProviderErrorKind::Unavailable);
    assert!(error.message.contains(&url), "{error}");
}
