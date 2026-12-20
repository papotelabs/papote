//! Papote's engine driving the real `claude` on the person's subscription: a tool call over
//! the MCP endpoint, then a second turn that resumes the session. Ignored by default (it costs
//! real usage); run with `cargo test -p papote-provider-claude-code --test integration live:: -- --ignored`.

use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig, Ports};
use papote_core::fakes::{CountingIds, FakeClock, MemoryStore, RecordingSink};
use papote_core::message::{Block, Role};
use papote_core::plugin::fake::FakePlugins;
use papote_core::provider::{ModelPrice, PriceTable};
use papote_core::providers::Providers;
use papote_core::store::Store;
use papote_provider_claude_code::detect::locate;
use papote_provider_claude_code::{ClaudeCodeProvider, Config};
use std::sync::Arc;

fn price() -> PriceTable {
    let p = ModelPrice {
        input: 1.0,
        output: 5.0,
        cache_read: 0.1,
        cache_write: 1.25,
    };
    PriceTable {
        models: Vec::new(),
        fallback: p,
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn a_turn_calls_a_papote_tool_and_the_next_one_resumes_the_session() {
    let Some(program) = locate(|k| std::env::var_os(k)) else {
        eprintln!("no claude here: nothing to check");
        return;
    };
    let data = tempfile::tempdir().unwrap();
    let provider = Arc::new(ClaudeCodeProvider::new(Config::new(
        Some(program),
        data.path().to_owned(),
        price(),
    )));
    let store = Arc::new(MemoryStore::default());
    let engine = Engine::new(
        Ports {
            store: store.clone(),
            providers: Providers::new(provider, "haiku").into(),
            plugins: Arc::new(FakePlugins::default()),
            clock: Arc::new(FakeClock::default()),
            ids: Arc::new(CountingIds::default()),
            sink: Arc::new(RecordingSink::default()),
        },
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
            max_tokens: 1024,
        },
    );
    let conv = engine
        .create_conversation(None, &Default::default())
        .await
        .unwrap()
        .id;

    let run = engine
        .send(
            &conv,
            "Use the papote rename tool to rename this conversation to Kestrel, then reply \
             with the single word done.",
        )
        .await
        .unwrap();
    engine.drive(&run).await.unwrap();
    let header = store.conversation(&conv).await.unwrap().unwrap();
    let messages = store.messages(&conv).await.unwrap();
    for m in &messages {
        eprintln!("{:?} {:?} {:?}", m.role, m.status, m.blocks);
    }
    assert_eq!(header.title, "Kestrel", "the tool ran through the engine");
    let session = header.outside_session.clone().unwrap();
    eprintln!("session {session:?}, cost {} micros", header.cost_micros);
    assert!(session.model.unwrap().starts_with("claude-haiku"));
    assert!(header.cost_micros > 0);
    assert!(messages.iter().any(|m| m.role == Role::Tool));

    let run = engine
        .send(
            &conv,
            "What name did you give it? Answer with that one word.",
        )
        .await
        .unwrap();
    engine.drive(&run).await.unwrap();
    let messages = store.messages(&conv).await.unwrap();
    let last = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Assistant)
        .unwrap();
    let text: String = last
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    eprintln!("second answer: {text}");
    assert!(text.contains("Kestrel"), "the session was resumed: {text}");
    let after = store.conversation(&conv).await.unwrap().unwrap();
    assert_eq!(
        after.outside_session.unwrap().session_id,
        session.session_id
    );
}
