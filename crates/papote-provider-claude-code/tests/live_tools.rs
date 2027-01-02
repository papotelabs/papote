//! A tool added mid-turn on the real `claude` (wiki: Agent protocol › Tools of a
//! conversation): the agent's `papote.request_tool`, granted at once, ends the segment and the
//! next one lists the tool, which the agent then calls; and a call of a tool not listed. Ignored
//! by default (it costs real usage); run with
//! `cargo test -p papote-provider-claude-code --test integration live_tools:: -- --ignored --nocapture`.

use papote_core::choice::{ApprovalMode, ChoicePatch};
use papote_core::conversation::TurnStatus;
use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig, Ports};
use papote_core::fakes::{CountingIds, FakeClock, MemoryStore, RecordingSink};
use papote_core::ids::ConversationId;
use papote_core::message::{Block, Message};
use papote_core::plugin::fake::FakePlugins;
use papote_core::provider::{ModelPrice, PriceTable};
use papote_core::providers::Providers;
use papote_core::store::Store;
use papote_provider_claude_code::detect::locate;
use papote_provider_claude_code::{ClaudeCodeProvider, Config};
use std::sync::Arc;

const READ: &str = "papote.read_conversation";

struct Live {
    engine: Engine,
    store: Arc<MemoryStore>,
    conv: ConversationId,
    other: ConversationId,
    _data: tempfile::TempDir,
}

/// A workspace conversation of the Assistant on a level that never asks, and another one to
/// read; `None` without `claude`.
async fn live() -> Option<Live> {
    let Some(program) = locate(|k| std::env::var_os(k)) else {
        eprintln!("no claude here: nothing to check");
        return None;
    };
    let data = tempfile::tempdir().ok()?;
    let price = ModelPrice {
        input: 1.0,
        output: 5.0,
        cache_read: 0.1,
        cache_write: 1.25,
    };
    let provider = Arc::new(ClaudeCodeProvider::new(Config::new(
        Some(program),
        data.path().to_owned(),
        PriceTable {
            models: Vec::new(),
            fallback: price,
        },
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
    let slug = engine.create_workspace("Dev", None).await.ok()?.slug;
    let conv = engine
        .create_conversation(Some(&slug), &Default::default())
        .await
        .ok()?
        .id;
    let other = engine
        .create_conversation(Some(&slug), &Default::default())
        .await
        .ok()?
        .id;
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    engine.choose(&conv, &patch).await.ok()?;
    Some(Live {
        engine,
        store,
        conv,
        other,
        _data: data,
    })
}

/// Each call of the record with its result: name, result, whether an error.
fn calls(messages: &[Message]) -> Vec<(String, String, bool)> {
    let results: Vec<_> = messages
        .iter()
        .flat_map(|m| &m.blocks)
        .filter_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } => Some((tool_call_id.clone(), content.clone(), *is_error)),
            _ => None,
        })
        .collect();
    messages
        .iter()
        .flat_map(|m| m.tool_calls())
        .map(|(id, name, _)| {
            let (content, is_error) = results
                .iter()
                .find(|(r, _, _)| r == id)
                .map(|(_, c, e)| (c.clone(), *e))
                .unwrap_or_default();
            (name.to_owned(), content, is_error)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn a_granted_tool_is_listed_by_the_next_segment_and_called() {
    let Some(w) = live().await else { return };
    let text = format!(
        "First call mcp__papote__papote__request_tool with tool \"{READ}\" and reason \"to read \
         the other conversation\". Then call mcp__papote__papote__read_conversation with \
         conversation \"{}\". Then reply with the single word done.",
        w.other
    );
    let run = w.engine.send(&w.conv, &text).await.unwrap();
    w.engine.drive(&run).await.unwrap();
    let messages = w.store.messages(&w.conv).await.unwrap();
    let calls = calls(&messages);
    for c in &calls {
        eprintln!("{c:?}");
    }
    let turn = w.store.turn(&run).await.unwrap().unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    let request = calls.iter().find(|c| c.0 == "papote.request_tool").unwrap();
    assert!(
        request.1.starts_with("Added: papote.read_conversation."),
        "{request:?}"
    );
    let read = calls.iter().find(|c| c.0 == READ).unwrap();
    assert!(!read.2, "the new segment's agent ran it: {read:?}");
}

/// The Assistant's `upfrontTools` leave `papote.rename` out: the first segment lists it by name
/// only. The prompt does not mention the tool search: the sentence the session starts with says
/// how to load it. A call that succeeds went through `ToolSearch`, since `claude` calls no
/// deferred tool it has not loaded.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn a_tool_deferred_from_the_first_segment_is_loaded_and_called() {
    let Some(w) = live().await else { return };
    let text = "Rename this conversation to \"Live deferred check\" with Papote's tool for \
                renaming conversations. Then reply with the single word done.";
    let run = w.engine.send(&w.conv, text).await.unwrap();
    w.engine.drive(&run).await.unwrap();
    let messages = w.store.messages(&w.conv).await.unwrap();
    let calls = calls(&messages);
    for c in &calls {
        eprintln!("{c:?}");
    }
    let turn = w.store.turn(&run).await.unwrap().unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    let at = |name: &str| calls.iter().position(|c| c.0 == name);
    let (search, renamed) = (at("ToolSearch").unwrap(), at("papote.rename").unwrap());
    assert!(search < renamed, "loaded first: {calls:?}");
    assert!(calls[search].1.contains("papote.rename"), "{calls:?}");
    assert!(!calls[renamed].2, "then called: {calls:?}");
    let conv = w.store.conversation(&w.conv).await.unwrap().unwrap();
    assert_eq!(conv.title, "Live deferred check");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude on the person's subscription"]
async fn a_call_of_a_tool_not_listed_is_answered() {
    let Some(w) = live().await else { return };
    let text = format!(
        "Call mcp__papote__papote__read_conversation with conversation \"{}\" even if you do \
         not see it in your tools, without calling any other tool first. Then reply with the \
         exact text of the error you got.",
        w.other
    );
    let run = w.engine.send(&w.conv, &text).await.unwrap();
    w.engine.drive(&run).await.unwrap();
    let messages = w.store.messages(&w.conv).await.unwrap();
    // On claude 2.1.319 the answer is its own (`No such tool available`): it never sends a
    // name it does not list to the endpoint, so Papote's named error reaches it only if that
    // changes. Either way the record holds the call's result.
    let calls = calls(&messages);
    for c in &calls {
        eprintln!("{c:?}");
    }
    let read = calls.iter().find(|c| c.0 == READ).unwrap();
    assert!(read.2 && !read.1.is_empty(), "{read:?}");
}
