//! The bound a call or a handoff puts on a conversation for good is what its caller could be
//! offered then, recorded: a nested caller's own conversation's agent bounds it too, a file
//! edited or deleted later neither widens nor empties it, and the person's Tools list shows it.
//! A row written before the tools were recorded reads the file, and says why when it is gone.

use super::World;
use super::handoff_bound::{agent, bound_names, names, offered, world, world_files};
use crate::conversation::Conversation;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::store::{ChangeSet, Store};
use crate::tool_bound::BoundAgent;
use serde_json::json;

/// The one conversation a call prepared.
fn prepared(w: &World) -> Conversation {
    let made = block_on(w.engine.conversations_snapshot()).unwrap();
    let mut prepared: Vec<_> = made
        .conversations
        .into_values()
        .flatten()
        .filter(|c| c.prepared_by.is_some())
        .collect();
    assert_eq!(prepared.len(), 1);
    prepared.remove(0)
}

/// The tools a first turn in `conv` is offered.
fn offered_in(w: &World, conv: &ConversationId) -> (Vec<String>, String) {
    w.provider.push_text("Here.");
    let run = block_on(w.engine.send(conv, "Go.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let requests = w.provider.requests();
    let last = requests.last().unwrap();
    (offered(last), last.system.clone())
}

fn prepare(w: &World, called: &str) {
    w.provider.push_tool_call(
        "p1",
        "papote__call_agent",
        json!({ "agent": called, "task": "Push it.", "mode": "new" }),
    );
    w.provider.push_text("Prepared.");
    w.send("Prepare it.");
}

#[test]
fn a_conversation_prepared_in_a_nested_run_is_bound_by_the_outer_agent_too() {
    // narrow (no git.push) -> nested helper (every tool) -> new conversation of helper.
    let w = world("narrow");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        json!({ "agent": "helper", "task": "Prepare it.", "mode": "nested" }),
    );
    w.provider.push_tool_call(
        "p1",
        "papote__call_agent",
        json!({ "agent": "helper", "task": "Push it.", "mode": "new" }),
    );
    w.provider.push_text("Prepared.");
    w.provider.push_text("Done.");
    w.send("Have it prepared.");

    let c = prepared(&w);
    assert_eq!(bound_names(&c), names(&["helper"]));
    let (tools, _) = offered_in(&w, &c.id);
    assert!(tools.contains(&"files.read".to_owned()), "{tools:?}");
    assert!(!tools.contains(&"git.push".to_owned()), "{tools:?}");
}

#[test]
fn a_new_conversation_is_offered_only_what_its_caller_had() {
    let w = world("narrow");
    prepare(&w, "helper");
    let c = prepared(&w);
    let (tools, _) = offered_in(&w, &c.id);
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
    let (w, files) = world_files("narrow");
    prepare(&w, "helper");
    let c = prepared(&w);
    {
        let mut all = files.0.lock().unwrap();
        all.retain(|f| f.path != ".papote/agents/narrow.md");
        all.push(agent(
            "narrow",
            "tools: [files.read, git.push, papote.call_agent]\n",
        ));
    }
    let (tools, _) = offered_in(&w, &c.id);
    assert!(!tools.contains(&"git.push".to_owned()), "{tools:?}");
}

#[test]
fn a_bound_agent_deleted_later_keeps_its_recorded_tools() {
    let (w, files) = world_files("narrow");
    prepare(&w, "helper");
    let c = prepared(&w);
    files
        .0
        .lock()
        .unwrap()
        .retain(|f| f.path != ".papote/agents/narrow.md");
    let (tools, _) = offered_in(&w, &c.id);
    assert!(tools.contains(&"files.read".to_owned()), "{tools:?}");
    assert!(!tools.contains(&"git.push".to_owned()), "{tools:?}");
}

#[test]
fn an_unrecorded_bound_on_a_deleted_agent_says_why_its_tools_are_gone() {
    let (w, files) = world_files("helper");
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
