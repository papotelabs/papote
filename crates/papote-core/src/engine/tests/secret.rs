//! Secret conversations in the engine: kept in memory beside the database's, told so, inherited
//! by the conversations they start, dropped for good when closed or deleted, and recorded
//! nowhere.

use super::outside_fake::{Do, FakeAgent};
use super::{asking_default, config};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::{Conversation, ConversationState, Workspace, WorkspaceSettings};
use crate::engine::{Engine, Ports};
use crate::fakes::{
    CountingIds, FakeClock, MemoryStore, RecordingSink, ScriptedProvider, block_on,
};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::message::{Block, Message};
use crate::outside::SessionStart;
use crate::plugin::fake::FakePlugins;
use crate::providers::Providers;
use crate::secret_conversations::SecretConversations;
use crate::store::{ChangeSet, Store};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;

struct Secret {
    engine: Engine,
    /// What the database would hold.
    behind: Arc<MemoryStore>,
    /// What the engine reads and writes.
    store: Arc<SecretConversations>,
    provider: Arc<ScriptedProvider>,
    sink: Arc<RecordingSink>,
    slug: WorkspaceSlug,
}

fn secret_world() -> Secret {
    let behind = Arc::new(MemoryStore::default());
    let store = Arc::new(SecretConversations::new(behind.clone()));
    let provider = Arc::new(ScriptedProvider::default());
    let sink = Arc::new(RecordingSink::default());
    let engine = Engine::new(
        Ports {
            store: store.clone(),
            providers: Providers::new(provider.clone(), "fake-model").into(),
            plugins: Arc::new(FakePlugins::default()),
            clock: Arc::new(FakeClock::default()),
            ids: Arc::new(CountingIds::default()),
            sink: sink.clone(),
        },
        config(),
    )
    .with_levels(asking_default())
    .with_activity_sink(sink.clone());
    let slug = WorkspaceSlug::parse("dev").unwrap();
    let dev = Workspace {
        slug: slug.clone(),
        name: "Dev".into(),
        settings: WorkspaceSettings::default(),
        folder: None,
        avatar: None,
    };
    block_on(store.commit(ChangeSet {
        workspaces: vec![dev],
        ..Default::default()
    }))
    .unwrap();
    Secret {
        engine,
        behind,
        store,
        provider,
        sink,
        slug,
    }
}

impl Secret {
    fn create(&self) -> Conversation {
        block_on(self.engine.create_conversation_with_secret(
            Some(&self.slug),
            &ChoicePatch::default(),
            None,
            true,
        ))
        .unwrap()
    }

    fn messages(&self, id: &ConversationId) -> Vec<Message> {
        block_on(self.store.messages(id)).unwrap()
    }

    fn drive(&self, id: &ConversationId, text: &str) {
        let run = block_on(self.engine.send(id, text)).unwrap();
        block_on(self.engine.drive(&run)).unwrap();
    }
}

fn text_of(m: &Message) -> String {
    m.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_secret_conversation_starts_in_memory_with_its_notice() {
    let w = secret_world();
    let before = w.behind.commits();
    let conv = w.create();

    assert!(conv.secret);
    assert_eq!(conv.message_count, 1);
    assert!(!conv.own_working_folder);
    // Never given to the store behind, which is the database's place.
    assert_eq!(w.behind.commits(), before);
    assert_eq!(block_on(w.behind.conversation(&conv.id)).unwrap(), None);
    assert!(block_on(w.behind.all_conversations()).unwrap().is_empty());
    // The wire says so, for the shell.
    let wire = serde_json::to_value(&conv).unwrap();
    assert_eq!(wire["secret"], json!(true));

    let notice = w.messages(&conv.id);
    assert_eq!(notice.len(), 1);
    let text = text_of(&notice[0]);
    for said in [
        "memory only",
        "restarts",
        "Activity",
        "Teacher",
        "started from it are secret",
        "whole history",
    ] {
        assert!(text.contains(said), "the notice says {said:?}: {text}");
    }
    // Listed like any other, and published.
    let listed = block_on(w.store.all_conversations()).unwrap();
    assert_eq!(listed.len(), 1);
}

#[test]
fn a_plain_conversation_is_not_secret_and_stays_on_the_database_side() {
    let w = secret_world();
    let conv = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    assert!(!conv.secret);
    assert!(block_on(w.behind.conversation(&conv.id)).unwrap().is_some());
    assert_eq!(serde_json::to_value(&conv).unwrap().get("secret"), None);
}

#[test]
fn a_turn_in_a_secret_conversation_writes_nothing_behind_and_no_activity() {
    let w = secret_world();
    let conv = w.create();
    let before = w.behind.commits();
    w.provider
        .push_tool_call("t1", "papote__nothing", json!({ "x": 1 }));
    w.provider.push_text("Noted.");
    w.drive(&conv.id, "My plans are private.");

    // Workspace-level bookkeeping may still commit; the conversation never does.
    assert!(w.behind.commits() >= before);
    assert!(block_on(w.behind.all_conversations()).unwrap().is_empty());
    assert!(block_on(w.behind.messages(&conv.id)).unwrap().is_empty());
    assert!(block_on(w.behind.turns(&conv.id)).unwrap().is_empty());
    assert!(w.sink.activities().is_empty(), "{:?}", w.sink.activities());
    let read = block_on(w.store.conversation(&conv.id)).unwrap().unwrap();
    assert_eq!(read.title, "My plans are private");
    assert_eq!(read.state, ConversationState::YourTurn);
    assert!(w.messages(&conv.id).len() >= 3, "the record is read back");
}

#[test]
fn the_agent_of_a_secret_conversation_is_told_so() {
    let w = secret_world();
    let conv = w.create();
    w.provider.push_text("Fine.");
    w.drive(&conv.id, "Hello.");
    let requests = w.provider.requests();
    assert!(requests[0].system.contains("This conversation is secret"));
    assert!(text_of(&requests[0].messages[0]).contains("memory only"));
}

#[test]
fn closing_a_secret_conversation_drops_it_for_good() {
    let w = secret_world();
    let conv = w.create();
    let done = block_on(w.engine.set_state(&conv.id, ConversationState::Ended)).unwrap();
    assert_eq!(done.state, ConversationState::Ended);
    assert_eq!(block_on(w.store.conversation(&conv.id)).unwrap(), None);
    assert_eq!(w.store.held(), 0);
    assert!(block_on(w.engine.restore(&conv.id)).is_err());
}

#[test]
fn deleting_a_secret_conversation_leaves_no_undo() {
    let w = secret_world();
    let conv = w.create();
    block_on(w.engine.delete(&conv.id)).unwrap();
    assert_eq!(w.store.held(), 0);
    assert!(block_on(w.store.messages(&conv.id)).unwrap().is_empty());
    assert!(
        block_on(w.store.deleted_conversations())
            .unwrap()
            .is_empty()
    );
    assert!(block_on(w.engine.restore(&conv.id)).is_err());
}

#[test]
fn a_conversation_started_from_a_secret_one_is_secret_and_goes_with_it() {
    let w = secret_world();
    let conv = w.create();
    let never = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&conv.id, &never)).unwrap();
    w.provider.push_tool_call(
        "p1",
        "papote__call_agent",
        json!({ "agent": "assistant", "task": "Look into it.", "mode": "new" }),
    );
    w.provider.push_text("Prepared.");
    let before = w.behind.commits();
    w.drive(&conv.id, "Prepare it.");

    let all = block_on(w.store.all_conversations()).unwrap();
    let child = all
        .iter()
        .find(|c| c.prepared_by.is_some())
        .expect("a prepared conversation");
    assert!(child.secret, "inherited");
    assert!(w.behind.commits() >= before);
    assert!(block_on(w.behind.all_conversations()).unwrap().is_empty());
    assert!(
        block_on(w.behind.conversation(&child.id))
            .unwrap()
            .is_none()
    );
    assert_eq!(w.messages(&child.id).len(), 1, "its own notice");
    assert!(w.sink.activities().is_empty());

    block_on(w.engine.delete(&conv.id)).unwrap();
    assert_eq!(w.store.held(), 0, "the child went with its parent");
}

#[test]
fn the_teacher_does_not_learn_from_a_secret_conversation() {
    let w = secret_world();
    let conv = w.create();
    let refused = block_on(w.engine.learn(&w.slug, &[conv.id], &ChoicePatch::default()));
    assert!(refused.is_err());
}

#[test]
fn ending_a_secret_conversation_writes_no_activity_even_through_record_state() {
    let w = secret_world();
    let conv = w.create();
    let done = block_on(w.engine.set_state(&conv.id, ConversationState::Ended)).unwrap();
    // The server's handler logs the header that came back, after the store let it go.
    w.engine.record_state(&done);
    assert!(w.sink.activities().is_empty(), "{:?}", w.sink.activities());

    // A plain conversation still is logged the same way.
    let plain = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    let done = block_on(w.engine.set_state(&plain.id, ConversationState::Ended)).unwrap();
    w.engine.record_state(&done);
    assert_eq!(w.sink.activities().len(), 1);
}

/// A secret conversation over a fake CLI agent, beside the database's store.
pub(super) fn on_cli() -> (
    Engine,
    Arc<FakeAgent>,
    WorkspaceSlug,
    Arc<SecretConversations>,
) {
    let behind = Arc::new(MemoryStore::default());
    let store = Arc::new(SecretConversations::new(behind));
    let agent = Arc::new(FakeAgent::default());
    let engine = Engine::new(
        Ports {
            store: store.clone(),
            providers: Providers::new(agent.clone(), "default")
                .with_reason("forced")
                .into(),
            plugins: Arc::new(FakePlugins::default()),
            clock: Arc::new(FakeClock::default()),
            ids: Arc::new(CountingIds::default()),
            sink: Arc::new(RecordingSink::default()),
        },
        config(),
    );
    let slug = block_on(engine.create_workspace("Dev", None)).unwrap().slug;
    (engine, agent, slug, store)
}

#[test]
fn a_cli_that_keeps_its_session_refuses_a_secret_conversation() {
    let (engine, _agent, slug, store) = on_cli();
    let refused = block_on(engine.create_conversation_with_secret(
        Some(&slug),
        &ChoicePatch::default(),
        None,
        true,
    ));
    assert!(matches!(
        refused,
        Err(crate::engine::EngineError::Invalid(_))
    ));
    assert_eq!(store.held(), 0, "nothing was left behind");
}

#[test]
fn a_secret_turn_on_a_cli_never_resumes_and_sends_the_whole_history() {
    let (engine, agent, slug, _store) = on_cli();
    agent.no_session.store(true, Ordering::SeqCst);
    let conv = block_on(engine.create_conversation_with_secret(
        Some(&slug),
        &ChoicePatch::default(),
        None,
        true,
    ))
    .unwrap();
    for (n, text) in ["First question.", "Second question."].iter().enumerate() {
        let _ = n;
        agent.script(vec![Do::Text("An answer."), Do::Finish]);
        let run = block_on(engine.send(&conv.id, text)).unwrap();
        block_on(engine.drive(&run)).unwrap();
    }
    let requests = agent.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert!(request.secret);
        assert!(
            matches!(request.session, SessionStart::New(_)),
            "never resumed"
        );
    }
    assert!(
        requests[1].prompt.contains("First question."),
        "the history is sent again"
    );
}

#[test]
fn a_side_call_of_a_secret_conversation_refuses_an_agent_that_keeps_its_session() {
    let (engine, agent, slug, _store) = on_cli();
    agent.no_session.store(true, Ordering::SeqCst);
    let conv = block_on(engine.create_conversation_with_secret(
        Some(&slug),
        &ChoicePatch::default(),
        None,
        true,
    ))
    .unwrap();
    agent.script(vec![Do::Text("An answer."), Do::Finish]);
    let run = block_on(engine.send(&conv.id, "A question.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    // The agent that would write the summary cannot turn its session saving off.
    agent.no_session.store(false, Ordering::SeqCst);

    let refused = block_on(engine.compact(&conv.id, None));

    assert!(
        matches!(refused, Err(crate::engine::EngineError::Invalid(ref why)) if why.contains("side call")),
        "{refused:?}"
    );
    assert_eq!(agent.requests().len(), 1, "the history was sent nowhere");
}
