//! The person's **Compact** on Papote's own loop: the refusals, the summary call and its
//! record, compacting again, another model, and the failures that leave the conversation as
//! it was.
//!
//! The title a compaction then asks for (`compact_title.rs`) has no script here: its call
//! fails, which never fails a compaction, and the title stays.

use super::agents::{start_with, with_agents};
use super::{World, world};
use crate::conversation::{CompactedBy, ConversationState};
use crate::engine::compact::{SUMMARY_HEAD, SUMMARY_SYSTEM, Summariser};
use crate::engine::{Engine, EngineError, Ports};
use crate::fakes::{Script, ScriptedProvider, block_on};
use crate::message::{Block, Message, Role};
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent, Usage};
use crate::providers::Providers;
use crate::store::{ChangeSet, Store};
use serde_json::json;
use std::sync::Arc;

fn compact(
    w: &World,
    with: Option<Summariser>,
) -> Result<crate::conversation::Conversation, EngineError> {
    block_on(w.engine.compact(&w.conv, with))
}

/// Queues a summary answering `text`, its call billed `input` tokens.
fn push_summary(w: &World, text: &str, input: u64) {
    w.provider.push(Script::Stream(vec![
        Ok(ProviderEvent::TextDelta(text.into())),
        Ok(ProviderEvent::Usage(Usage {
            input_tokens: input,
            ..Usage::default()
        })),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ]));
}

fn set_state(w: &World, state: ConversationState) {
    let mut conv = w.conversation();
    conv.state = state;
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
}

/// The text the summariser was sent, in its one message.
fn prompt_of(w: &World, call: usize) -> String {
    let request = &w.provider.requests()[call];
    assert_eq!(request.messages.len(), 1);
    assert_eq!(request.messages[0].role, Role::User);
    match &request.messages[0].blocks[..] {
        [Block::Text { text }] => text.clone(),
        other => panic!("one text block expected: {other:?}"),
    }
}

/// A world of two turns, `first` then `second`, answered.
fn talked() -> World {
    let w = world();
    w.provider.push_text("One.");
    w.send("First question");
    w.provider.push_text("Two.");
    w.send("Second question");
    w
}

fn conflict(r: Result<crate::conversation::Conversation, EngineError>) -> String {
    match r {
        Err(EngineError::Conflict(m)) => m,
        other => panic!("conflict expected: {other:?}"),
    }
}

#[test]
fn a_conversation_with_nothing_said_has_nothing_to_compact() {
    let w = world();
    assert!(conflict(compact(&w, None)).contains("nothing to compact"));
    assert!(w.provider.requests().is_empty());
    assert!(w.conversation().compactions.is_empty());
}

#[test]
fn an_unknown_conversation_is_not_found() {
    let mut w = world();
    w.conv = crate::ids::ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
    assert!(matches!(
        compact(&w, None),
        Err(EngineError::NotFound { .. })
    ));
}

#[test]
fn papote_summarises_the_history_and_records_it() {
    let w = talked();
    let before = w.conversation();
    let last = w.messages().last().unwrap().id.clone();
    push_summary(&w, "  \n## Goals\nAnswer two questions.\n ", 1_000);

    let conv = compact(&w, None).unwrap();

    assert_eq!(conv.compactions.len(), 1);
    let c = &conv.compactions[0];
    assert_eq!(c.up_to, last);
    assert_eq!(c.by, CompactedBy::Papote);
    // Trimmed of the whitespace around it.
    assert_eq!(
        c.summary.as_deref(),
        Some("## Goals\nAnswer two questions.")
    );
    assert_eq!(c.model, "fake/fake-model");
    assert!(c.tokens_before.is_some_and(|t| t > 0));
    // $1 a million input tokens: a thousand cost a thousand micros, counted in the
    // conversation.
    assert_eq!(c.cost_micros, 1_000);
    assert_eq!(conv.cost_micros, before.cost_micros + 1_000);
    // Saved, not only returned.
    assert_eq!(w.conversation().compactions, conv.compactions);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);

    // One call, the conversation's model, its instructions, no tools, the transcript.
    let request = &w.provider.requests()[2];
    assert_eq!(request.model, "fake-model");
    assert_eq!(request.system, SUMMARY_SYSTEM);
    assert!(request.tools.is_empty());
    let prompt = prompt_of(&w, 2);
    assert!(prompt.contains("Person: First question"), "{prompt}");
    assert!(prompt.contains("Assistant: Two."), "{prompt}");
    assert!(prompt.ends_with("Do not continue it."), "{prompt}");
    // The person keeps every message.
    assert_eq!(w.messages().len(), 4);
}

#[test]
fn the_next_turn_starts_from_the_summary() {
    let w = talked();
    push_summary(&w, "S1", 0);
    compact(&w, None).unwrap();
    w.provider.push_text("Three.");
    w.send("Third question");

    let request = w.provider.requests().last().unwrap().clone();
    let sent = serde_json::to_string(&request.messages).unwrap();
    assert!(sent.contains("S1") && sent.contains("[Papote] This conversation was compacted"));
    assert!(!sent.contains("First question"), "{sent}");
    assert!(sent.contains("Third question"), "{sent}");
}

#[test]
fn compacting_again_needs_something_said_since_and_covers_the_previous_summary() {
    let w = talked();
    push_summary(&w, "S1", 0);
    compact(&w, None).unwrap();
    let calls = w.provider.requests().len();

    assert!(conflict(compact(&w, None)).contains("since the last compaction"));
    assert_eq!(w.conversation().compactions.len(), 1);
    assert_eq!(w.provider.requests().len(), calls, "no call when refused");

    w.provider.push_text("Three.");
    w.send("Third question");
    let calls = w.provider.requests().len();
    push_summary(&w, "S2", 0);
    let conv = compact(&w, None).unwrap();

    assert_eq!(conv.compactions.len(), 2);
    assert_eq!(conv.compactions[1].summary.as_deref(), Some("S2"));
    assert_eq!(conv.compactions[1].up_to, w.messages().last().unwrap().id);
    let prompt = prompt_of(&w, calls);
    assert!(
        prompt.contains(SUMMARY_HEAD) && prompt.contains("S1"),
        "{prompt}"
    );
    assert!(!prompt.contains("First question"), "{prompt}");
    assert!(prompt.contains("Third question"), "{prompt}");
}

#[test]
fn it_runs_on_the_persons_turn_only() {
    let w = talked();
    for state in [ConversationState::Working, ConversationState::NeedsYou] {
        set_state(&w, state);
        assert!(conflict(compact(&w, None)).contains("on your turn only"));
    }
    set_state(&w, ConversationState::Ended);
    assert!(conflict(compact(&w, None)).contains("ended"));
    assert_eq!(
        w.provider.requests().len(),
        2,
        "no summary call when refused"
    );
    assert!(w.conversation().compactions.is_empty());

    // A conversation marked done is the person's to compact.
    set_state(&w, ConversationState::Done);
    push_summary(&w, "S", 0);
    let conv = compact(&w, None).unwrap();
    assert_eq!(conv.compactions.len(), 1);
    assert_eq!(conv.state, ConversationState::Done);
}

#[test]
fn it_is_busy_while_another_action_holds_the_conversation() {
    let w = talked();
    let _held = w.engine.hold(&w.conv).unwrap();
    assert!(matches!(compact(&w, None), Err(EngineError::Busy)));
    assert!(w.conversation().compactions.is_empty());
}

#[test]
fn a_summariser_at_a_provider_that_is_not_configured_is_invalid() {
    let w = talked();
    let with = Summariser {
        provider: "nowhere".into(),
        model: "m".into(),
    };
    match compact(&w, Some(with)) {
        Err(EngineError::Invalid(m)) => assert!(m.contains("nowhere"), "{m}"),
        other => panic!("invalid expected: {other:?}"),
    }
    assert!(w.conversation().compactions.is_empty());
    // The hold was let go: the conversation can be compacted at once.
    push_summary(&w, "S", 0);
    assert!(compact(&w, None).is_ok());
}

/// `w`'s engine with a second provider, `other`.
fn with_other(w: &World) -> (Engine, Arc<ScriptedProvider>) {
    let other = Arc::new(ScriptedProvider::named("other"));
    let engine = Engine::new(
        Ports {
            store: w.store.clone(),
            providers: Providers::new(w.provider.clone(), "fake-model")
                .with(other.clone(), "fake-small")
                .into(),
            plugins: w.plugins.clone(),
            clock: w.clock.clone(),
            ids: w.ids.clone(),
            sink: w.sink.clone(),
        },
        super::config(),
    );
    (engine, other)
}

#[test]
fn the_person_may_pick_another_model_to_summarise_with() {
    let w = talked();
    let (engine, other) = with_other(&w);
    other.push_text("Other's summary");
    let with = Summariser {
        provider: "other".into(),
        model: "fake-small".into(),
    };
    let conv = block_on(engine.compact(&w.conv, Some(with))).unwrap();

    let c = &conv.compactions[0];
    assert_eq!(c.summary.as_deref(), Some("Other's summary"));
    assert_eq!(c.model, "other/fake-small");
    assert_eq!(c.by, CompactedBy::Papote);
    assert_eq!(other.requests()[0].model, "fake-small");
    assert!(
        w.provider
            .requests()
            .iter()
            .all(|r| r.system != SUMMARY_SYSTEM),
        "the conversation's provider not asked for the summary"
    );
}

#[test]
fn the_conversations_own_model_named_explicitly_is_the_same_as_none() {
    let w = talked();
    push_summary(&w, "S", 0);
    let with = Summariser {
        provider: "fake".into(),
        model: "fake-model".into(),
    };
    let conv = compact(&w, Some(with)).unwrap();
    assert_eq!(conv.compactions[0].model, "fake/fake-model");
}

#[test]
fn an_empty_summary_is_a_failure_and_changes_nothing() {
    let w = talked();
    let before = w.conversation();
    push_summary(&w, " \n\t\u{3000}", 500);
    match compact(&w, None) {
        Err(EngineError::Provider(m)) => assert!(m.contains("empty summary"), "{m}"),
        other => panic!("provider error expected: {other:?}"),
    }
    let after = w.conversation();
    assert!(after.compactions.is_empty());
    assert_eq!(after.cost_micros, before.cost_micros);
}

#[test]
fn a_provider_that_refuses_or_breaks_fails_the_compaction() {
    let w = talked();
    w.provider.push(Script::Refuse(ProviderError::new(
        ProviderErrorKind::Unavailable,
        "down",
    )));
    assert!(matches!(compact(&w, None), Err(EngineError::Provider(m)) if m == "down"));

    w.provider.push(Script::Stream(vec![
        Ok(ProviderEvent::TextDelta("half".into())),
        Err(ProviderError::new(ProviderErrorKind::Other, "cut")),
    ]));
    assert!(matches!(compact(&w, None), Err(EngineError::Provider(m)) if m == "cut"));
    assert!(w.conversation().compactions.is_empty());
}

#[test]
fn a_multibyte_summary_is_kept_whole() {
    let w = world();
    w.provider.push_text("Réponse: 日本語 ✓");
    w.send("Écris en 日本語 🎌");
    push_summary(&w, "\u{3000}Résumé: 日本語 🎌\n", 0);
    let conv = compact(&w, None).unwrap();
    assert_eq!(
        conv.compactions[0].summary.as_deref(),
        Some("Résumé: 日本語 🎌")
    );
    let prompt = prompt_of(&w, 1);
    assert!(prompt.contains("Person: Écris en 日本語 🎌"), "{prompt}");
}

#[test]
fn a_nested_runs_messages_are_not_summarised() {
    let (mut w, _files) = with_agents();
    start_with(&mut w, "assistant");
    let patch = crate::choice::ChoicePatch {
        approval_mode: Some(crate::choice::ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        json!({ "agent": "reviewer", "task": "Review main.rs.", "mode": "nested" }),
    );
    w.provider.push_text("Looks fine.");
    w.provider.push_text("The reviewer says it looks fine.");
    w.send("Get main.rs reviewed.");
    let calls = w.provider.requests().len();

    push_summary(&w, "S", 0);
    let conv = compact(&w, None).unwrap();

    let prompt = prompt_of(&w, calls);
    assert!(prompt.contains("Person: Get main.rs reviewed."), "{prompt}");
    assert!(!prompt.contains("Person: Review main.rs."), "{prompt}");
    assert!(!prompt.contains("Assistant: Looks fine."), "{prompt}");
    // It ends at the conversation's own last message, not the nested run's.
    let own_last: Vec<Message> = w.messages();
    let last = own_last
        .iter()
        .rev()
        .find(|m| {
            m.blocks
                .iter()
                .any(|b| matches!(b, Block::Text { text } if text.contains("The reviewer says")))
        })
        .unwrap();
    assert_eq!(conv.compactions[0].up_to, last.id);
}

/// A message of the conversation's own thread holding `blocks`.
fn said(w: &World, role: Role, blocks: Vec<Block>) -> Message {
    let last = w.messages().last().unwrap().clone();
    Message {
        id: crate::ids::MessageId::generate(w.ids.as_ref()),
        conversation_id: w.conv.clone(),
        turn_id: last.turn_id,
        role,
        status: crate::message::MessageStatus::Complete,
        created_at: last.created_at,
        blocks,
        prompt_sources: None,
        agent: None,
    }
}

#[test]
fn the_summary_marks_a_links_result_as_its_servers_not_a_plugins() {
    use crate::ids::ToolCallId;
    use crate::link::draft::DraftClients;
    use crate::link::fake::{FakeLinkPlugins, FakeLinkStore, FakeMcpClient};
    use crate::link::fake_secrets::FakeLinkSecrets;
    use crate::link::{LinkId, LinkPorts, LinkStore};

    let w = talked();
    let acme = LinkId::parse("acme").unwrap();
    let link = crate::link::Link::new(
        acme.clone(),
        "Acme".into(),
        "https://acme.example/mcp".into(),
        crate::link::record::LinkAuth::None,
    );
    let store = Arc::new(FakeLinkStore::with([link]));
    block_on(store.set_enabled(&w.slug, &acme, true)).unwrap();
    let client = Arc::new(FakeMcpClient::default());
    let drafts: DraftClients = {
        let client = client.clone();
        Arc::new(move |_| client.clone())
    };
    let ports = LinkPorts {
        store,
        secrets: Arc::new(FakeLinkSecrets::default()),
        drafts,
        plugins: Arc::new(FakeLinkPlugins::default()),
        clock: w.clock.clone(),
    };
    let engine = w.restarted().with_link_ports(ports);

    let call = |id: &str, name: &str| Block::ToolCall {
        id: ToolCallId(id.into()),
        name: name.into(),
        input: json!({}),
        started_at: None,
    };
    let result = |id: &str, content: &str| Block::ToolResult {
        tool_call_id: ToolCallId(id.into()),
        content: content.into(),
        is_error: false,
        command: None,
        failure: None,
        images: Vec::new(),
    };
    let calls = said(
        &w,
        Role::Assistant,
        vec![call("t1", "acme.search"), call("t2", "git.log")],
    );
    let results = said(
        &w,
        Role::Tool,
        vec![
            result("t1", "from the link"),
            result("t2", "from the plugin"),
        ],
    );
    let closing = said(
        &w,
        Role::Assistant,
        vec![Block::Text {
            text: "Done.".into(),
        }],
    );
    block_on(w.store.commit(ChangeSet {
        messages: vec![calls, results, closing],
        ..Default::default()
    }))
    .unwrap();
    let calls_made = w.provider.requests().len();

    push_summary(&w, "S", 0);
    block_on(engine.compact(&w.conv, None)).unwrap();

    let prompt = prompt_of(&w, calls_made);
    assert!(
        prompt.contains(
            &crate::link::text::mark_link_output(&acme, "from the link").replace('\n', " ")
        ),
        "{prompt}"
    );
    assert!(
        prompt.contains(
            &crate::plugin::plugin_text::mark_tool_result("git.log", "from the plugin")
                .replace('\n', " ")
        ),
        "{prompt}"
    );
}
