//! The real check against the Ollama on this machine, run by hand:
//! `PAPOTE_OLLAMA_MODEL=qwen3:4b cargo test -p papote-provider-ollama live -- --ignored --nocapture`.
//! A system prompt of about 44,000 tokens (Papote's is about that with its tools), a code word
//! in the first turn, then a long second turn that asks for it: the old `/v1` path, run at
//! Ollama's default context, lost the first turn. Prints the answer, its counts, the time to
//! the first token, the speed, and what `/api/ps` says of the loaded model (whether it spills
//! from the GPU).

use super::*;
use papote_core::ids::{ConversationId, MessageId, RunId};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::provider::{ModelRequest, Provider, ProviderEvent, Usage};
use papote_core::time::Timestamp;
use std::time::{Duration, Instant};

fn msg(n: u8, role: Role, text: String) -> Message {
    Message::new(
        MessageId::parse(&format!("m_{n:026}")).expect("id"),
        ConversationId::parse(&format!("c_{:026}", 1)).expect("id"),
        RunId::parse(&format!("r_{:026}", 1)).expect("id"),
        role,
        MessageStatus::Complete,
        Timestamp(0),
        vec![Block::Text { text }],
    )
}

fn conversation(model: &str) -> ModelRequest {
    let rules: Vec<String> = (0..3300)
        .map(|i| format!("Rule {i}: keep the answer short and plain."))
        .collect();
    let log: Vec<String> = (0..200)
        .map(|i| format!("Note {i}: the weather log says nothing of interest today."))
        .collect();
    let second = format!(
        "Here is a log to ignore:\n{}\n\nNow, what was the code word I gave you in my first \
         message? Answer with the code word only.",
        log.join("\n")
    );
    ModelRequest {
        model: model.to_owned(),
        system: rules.join("\n"),
        messages: vec![
            msg(
                1,
                Role::User,
                "Remember this code word for later: PAPAYA-7. Reply only \"Noted.\"".into(),
            ),
            msg(2, Role::Assistant, "Noted.".into()),
            msg(3, Role::User, second),
        ],
        tools: vec![],
        max_tokens: 8192,
        effort: None,
        attachments: Default::default(),
    }
}

#[tokio::test]
#[ignore = "calls the Ollama on this machine and loads a model with a large context"]
async fn live_the_second_turn_remembers_the_first() {
    let model = std::env::var("PAPOTE_OLLAMA_MODEL").unwrap_or_else(|_| "qwen3:4b".into());
    let p = provider(DEFAULT_BASE_URL, Vec::new()).expect("provider");
    let start = Instant::now();
    let mut stream = p.stream(&conversation(&model)).await.expect("opens");
    let (mut first, mut text, mut usage) = (None::<Duration>, String::new(), Usage::default());
    while let Some(event) = stream.next_event().await {
        match event.expect("no error") {
            ProviderEvent::TextDelta(t) => {
                first.get_or_insert(start.elapsed());
                text.push_str(&t);
            }
            ProviderEvent::ThinkingDelta(_) => {
                first.get_or_insert(start.elapsed());
            }
            ProviderEvent::Usage(u) => usage = u,
            _ => {}
        }
    }
    let total = start.elapsed();
    let first = first.unwrap_or(total);
    let writing = (total - first).as_secs_f64().max(0.001);
    println!("model: {model}");
    println!("answer: {:?}", text.trim());
    println!(
        "prompt tokens: {} (cached {}), output tokens: {}",
        usage.input_tokens + usage.cache_read_tokens,
        usage.cache_read_tokens,
        usage.output_tokens
    );
    println!(
        "first token after {:.1} s, then {:.1} tokens/s, {:.1} s in all",
        first.as_secs_f64(),
        usage.output_tokens as f64 / writing,
        total.as_secs_f64()
    );
    let ps = reqwest::get(format!("{DEFAULT_BASE_URL}/api/ps"))
        .await
        .expect("ps")
        .text()
        .await
        .expect("ps text");
    println!("/api/ps: {ps}");
    assert!(
        text.contains("PAPAYA-7"),
        "the first turn was lost: {text:?}"
    );
}
