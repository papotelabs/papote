//! A purge tells the outside agents, so they remove their own files of the conversation
//! (Claude Code's copies of its images); a deletion still within its undo window does not.

use super::outside_fake::{Do, FakeAgent};
use crate::engine::lifecycle::DEFAULT_UNDO_WINDOW_MS;
use crate::engine::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig, Ports};
use crate::fakes::{CountingIds, FakeClock, MemoryStore, RecordingSink, block_on};
use crate::ids::ConversationId;
use crate::plugin::fake::FakePlugins;
use crate::providers::Providers;
use std::sync::Arc;

struct World {
    engine: Engine,
    agent: Arc<FakeAgent>,
    clock: Arc<FakeClock>,
    conv: ConversationId,
}

fn world() -> World {
    let agent = Arc::new(FakeAgent::default());
    let clock = Arc::new(FakeClock::default());
    let engine = Engine::new(
        Ports {
            store: Arc::new(MemoryStore::default()),
            providers: Providers::new(agent.clone(), "default").into(),
            plugins: Arc::new(FakePlugins::default()),
            clock: clock.clone(),
            ids: Arc::new(CountingIds::default()),
            sink: Arc::new(RecordingSink::default()),
        },
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
            max_tokens: 1024,
        },
    );
    let slug = block_on(engine.create_workspace("Dev", None)).unwrap().slug;
    let conv = block_on(engine.create_conversation(Some(&slug), &Default::default()))
        .unwrap()
        .id;
    agent.script(vec![Do::Start("claude-ran"), Do::Text("Hi."), Do::Finish]);
    let run = block_on(engine.send(&conv, "Hello.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    World {
        engine,
        agent,
        clock,
        conv,
    }
}

impl World {
    fn forgotten(&self) -> Vec<ConversationId> {
        self.agent.forgotten.lock().unwrap().clone()
    }
}

#[test]
fn segments_name_their_conversation() {
    let w = world();
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].conversation, w.conv);
}

#[test]
fn the_agent_forgets_a_conversation_at_its_purge_not_at_its_deletion() {
    let w = world();
    block_on(w.engine.delete(&w.conv)).unwrap();
    assert!(block_on(w.engine.purge_due()).unwrap().is_empty());
    assert!(w.forgotten().is_empty(), "Undo must still find its files");

    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    assert_eq!(
        block_on(w.engine.purge_due()).unwrap(),
        std::slice::from_ref(&w.conv)
    );
    assert_eq!(w.forgotten(), std::slice::from_ref(&w.conv));
}

#[test]
fn a_restored_conversation_is_never_forgotten() {
    let w = world();
    block_on(w.engine.delete(&w.conv)).unwrap();
    block_on(w.engine.restore(&w.conv)).unwrap();
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    assert!(block_on(w.engine.purge_due()).unwrap().is_empty());
    assert!(w.forgotten().is_empty());
}

#[test]
fn a_deletion_finished_at_start_is_forgotten_too() {
    let w = world();
    block_on(w.engine.delete(&w.conv)).unwrap();
    assert_eq!(block_on(w.engine.finish_deletions()).unwrap(), 1);
    assert_eq!(w.forgotten(), std::slice::from_ref(&w.conv));
}
