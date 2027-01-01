//! The bound a call or a handoff puts on a conversation for good is what its caller could be
//! offered then, recorded: a nested caller's own conversation's agent bounds it too, a file
//! edited or deleted later neither widens nor empties it, and the person's Tools list shows it.
//! A row written before the tools were recorded reads the file, and says why when it is gone.
//! Shown on conversations a call started (mode `start`), which keep it; one only prepared
//! (`new`) loses it when the person sends it ([`super::prepared_tools`]).

use super::World;
use super::call_start::Starter;
use super::handoff_bound::{agent, bound_names, names, offered};
use super::prepared_tools::{made_by, starting_world};
use crate::conversation::Conversation;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::store::{ChangeSet, Store};
use crate::tool_bound::BoundAgent;
use serde_json::json;

/// The tools a first turn the person sends in `conv` is offered.
fn offered_in(w: &World, conv: &ConversationId) -> (Vec<String>, String) {
    w.provider.push_text("Here.");
    let run = block_on(w.engine.send(conv, "Go.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let requests = w.provider.requests();
    let last = requests.last().unwrap();
    (offered(last), last.system.clone())
}

/// The tools the turn a call started is offered, once driven.
fn offered_started(w: &World, turns: &Starter) -> Vec<String> {
    w.provider.push_text("Here.");
    let run = turns.turns().last().cloned().unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    offered(w.provider.requests().last().unwrap())
}

/// Has the world's agent start a conversation of `called`, not driven yet.
fn start(w: &World, called: &str) -> Conversation {
    w.provider.push_tool_call(
        "p1",
        "papote__call_agent",
        json!({ "agent": called, "task": "Push it.", "mode": "start" }),
    );
    w.provider.push_text("Started.");
    w.send("Start it.");
    made_by(w, &w.conv)
}

#[test]
fn a_conversation_started_in_a_nested_run_is_bound_by_the_outer_agent_too() {
    // narrow (no git.push) -> nested helper (every tool) -> started conversation of helper.
    let (w, _, turns) = starting_world("narrow");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        json!({ "agent": "helper", "task": "Start it.", "mode": "nested" }),
    );
    w.provider.push_tool_call(
        "p1",
        "papote__call_agent",
        json!({ "agent": "helper", "task": "Push it.", "mode": "start" }),
    );
    w.provider.push_text("Started.");
    w.provider.push_text("Done.");
    w.send("Have it started.");

    let c = made_by(&w, &w.conv);
    assert_eq!(bound_names(&c), names(&["helper"]));
    let tools = offered_started(&w, &turns);
    assert!(tools.contains(&"files.read".to_owned()), "{tools:?}");
    assert!(!tools.contains(&"git.push".to_owned()), "{tools:?}");
}

#[test]
fn a_started_conversation_is_offered_only_what_its_caller_had() {
    let (w, _, turns) = starting_world("narrow");
    let c = start(&w, "helper");
    let tools = offered_started(&w, &turns);
    assert!(tools.contains(&"files.read".to_owned()), "{tools:?}");
    assert!(!tools.contains(&"git.push".to_owned()), "{tools:?}");

    // The person's Tools list says the same, and by whom.
    let view = block_on(w.engine.conversation_tools(&c.id)).unwrap();
    assert_eq!(view.bound_by, names(&["narrow"]));
    assert!(view.offered.iter().all(|t| t.name != "git.push"));
    assert!(view.not_offered.iter().any(|t| t.name == "git.push"));
}

#[test]
fn a_bound_agents_file_widened_later_does_not_widen_the_bound() {
    let (w, files, turns) = starting_world("narrow");
    start(&w, "helper");
    {
        let mut all = files.0.lock().unwrap();
        all.retain(|f| f.path != ".papote/agents/narrow.md");
        all.push(agent(
            "narrow",
            "tools: [files.read, git.push, papote.call_agent]\n",
        ));
    }
    let tools = offered_started(&w, &turns);
    assert!(!tools.contains(&"git.push".to_owned()), "{tools:?}");
}

#[test]
fn a_bound_agent_deleted_later_keeps_its_recorded_tools() {
    let (w, files, turns) = starting_world("narrow");
    start(&w, "helper");
    files
        .0
        .lock()
        .unwrap()
        .retain(|f| f.path != ".papote/agents/narrow.md");
    let tools = offered_started(&w, &turns);
    assert!(tools.contains(&"files.read".to_owned()), "{tools:?}");
    assert!(!tools.contains(&"git.push".to_owned()), "{tools:?}");
}

#[test]
fn an_unrecorded_bound_on_a_deleted_agent_says_why_its_tools_are_gone() {
    let (w, files, _) = starting_world("helper");
    let mut conv = w.conversation();
    conv.tool_bound = vec![BoundAgent {
        agent: "narrow".into(),
        tools: None,
    }];
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
    files
        .0
        .lock()
        .unwrap()
        .retain(|f| f.path != ".papote/agents/narrow.md");
    let (tools, system) = offered_in(&w, &w.conv);
    assert_eq!(
        tools,
        names(&["papote.ask", "papote.confirm", "papote.notify"])
    );
    assert!(
        system.contains(
            "The agent `narrow` (it bounds this conversation's tools) is no longer found"
        ),
        "{system}"
    );
}
