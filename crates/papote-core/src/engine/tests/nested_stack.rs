//! The stack a `papote.call_agent` tree takes: a nested run is driven beside its caller
//! ([`crate::engine::beside`]), so a deeper tree takes no more stack than a shallow one.
//!
//! Driven inside its caller's call, each level cost an unoptimised build about 0.5 MB on
//! Papote's loop and 0.9 MB on an outside agent's: a tree three deep took 1.7 MB and 3.5 MB,
//! and the server's worker threads have 2 MiB (the crashes of 2026-12-14).

use super::agents::{Files, file};
use super::call_agent::call;
use super::outside_fake::{Do, FakeAgent};
use crate::call_agent::MAX_DEPTH;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::engine::{DEFAULT_SYSTEM_PROMPT, Engine, EngineConfig, Ports};
use crate::fakes::{CountingIds, MemoryStore, RecordingSink, ScriptedProvider, block_on};
use crate::plugin::fake::FakePlugins;
use crate::provider::Provider;
use crate::providers::Providers;
use crate::store::{ChangeSet, Store};
use crate::time::{Clock, Timestamp};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

/// Half the stack of a worker thread of the server's runtime (tokio's default, 2 MiB): what
/// the engine may take of it at the deepest tree, in an unoptimised build.
const BUDGET: usize = 1024 * 1024;

/// What a level of nesting may add: none is expected, the rest allows for a compiler's whims.
const PER_LEVEL: usize = 32 * 1024;

/// A clock that records the lowest stack address it was read from: the engine reads it at
/// every save, at each level of the tree.
struct ProbeClock {
    now: AtomicI64,
    low: AtomicUsize,
}

impl Clock for ProbeClock {
    #[inline(never)]
    fn now(&self) -> Timestamp {
        let here = 0u8;
        self.low
            .fetch_min(std::ptr::from_ref(&here).addr(), Ordering::SeqCst);
        Timestamp(self.now.fetch_add(1, Ordering::SeqCst))
    }
}

/// Drives a turn of `provider`'s whose calls nest `depth` deep and returns the stack it took,
/// in bytes, from the frame that drives it.
fn stack_of(provider: Arc<dyn Provider>, model: &str, depth: usize) -> usize {
    let store = Arc::new(MemoryStore::default());
    let clock = Arc::new(ProbeClock {
        now: AtomicI64::new(1_767_225_600_000),
        low: AtomicUsize::new(usize::MAX),
    });
    let files = Arc::new(Files::default());
    files.0.lock().unwrap().push(file(
        ".papote/agents/helper.md",
        "---\nname: helper\ndescription: Helps.\n---\nHelp the agent that calls you.",
    ));
    let engine = Engine::new(
        Ports {
            store: store.clone(),
            providers: Providers::new(provider, model).with_reason("forced").into(),
            plugins: Arc::new(FakePlugins::default()),
            clock: clock.clone(),
            ids: Arc::new(CountingIds::default()),
            sink: Arc::new(RecordingSink::default()),
        },
        EngineConfig {
            system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
            max_tokens: 1024,
        },
    )
    .with_agent_files(files);
    let slug = block_on(engine.create_workspace("Dev", None)).unwrap().slug;
    let mut ws = block_on(store.workspace(&slug)).unwrap().unwrap();
    ws.folder = Some("C:\\dev".into());
    block_on(store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();
    let never_ask = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    let conv = block_on(engine.create_conversation(Some(&slug), &never_ask))
        .unwrap()
        .id;
    let run = block_on(engine.send(&conv, "Go deep.")).unwrap();
    clock.low.store(usize::MAX, Ordering::SeqCst);
    let here = 0u8;
    let top = std::ptr::from_ref(&here).addr();
    block_on(engine.drive(&run)).unwrap();

    let turns = block_on(store.turns(&conv)).unwrap();
    assert!(turns.iter().all(|t| t.status == TurnStatus::Completed));
    assert_eq!(turns.iter().filter(|t| t.is_nested()).count(), depth);
    top - clock.low.load(Ordering::SeqCst)
}

const CALLS: [&str; MAX_DEPTH] = ["c1", "c2", "c3"];

fn nested_call() -> serde_json::Value {
    call("helper", "Go on.", "nested")
}

/// Papote's own loop, each agent calling the next `depth` deep.
fn loop_tree(depth: usize) -> usize {
    let provider = Arc::new(ScriptedProvider::default());
    for id in &CALLS[..depth] {
        provider.push_tool_call(id, "papote__call_agent", nested_call());
    }
    for _ in 0..=depth {
        provider.push_text("Done.");
    }
    stack_of(provider, "fake-model", depth)
}

/// An outside agent (Claude Code), each of its segments calling the next `depth` deep.
fn outside_tree(depth: usize) -> usize {
    let agent = Arc::new(FakeAgent::default());
    for id in &CALLS[..depth] {
        agent.script(vec![
            Do::Start("claude-ran"),
            Do::Step,
            Do::Call(id, "papote__call_agent", nested_call()),
            Do::EndStep,
            Do::Ask(id),
            Do::Step,
            Do::Text("Back."),
            Do::EndStep,
            Do::Finish,
        ]);
    }
    agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Done."),
        Do::EndStep,
        Do::Finish,
    ]);
    stack_of(agent, "default", depth)
}

/// Measures on a thread with room to spare: a tree that takes too much fails the test with
/// its numbers, where a thread of the usual size would end the test run on an overflow.
fn measured(tree: fn(usize) -> usize) -> (usize, usize) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || (tree(1), tree(MAX_DEPTH)))
        .unwrap()
        .join()
        .unwrap()
}

fn assert_flat(what: &str, (one, deepest): (usize, usize)) {
    assert!(
        deepest <= one + (MAX_DEPTH - 1) * PER_LEVEL,
        "{what}: a tree {MAX_DEPTH} deep took {deepest} bytes of stack, one nested call {one}: \
         a nested run is polled inside its caller's call again"
    );
    assert!(
        deepest <= BUDGET,
        "{what}: a tree {MAX_DEPTH} deep took {deepest} bytes of stack, over {BUDGET}"
    );
}

#[test]
fn a_deeper_tree_of_papotes_loop_takes_no_more_stack() {
    assert_flat("Papote's loop", measured(loop_tree));
}

#[test]
fn a_deeper_tree_of_an_outside_agent_takes_no_more_stack() {
    assert_flat("an outside agent", measured(outside_tree));
}
