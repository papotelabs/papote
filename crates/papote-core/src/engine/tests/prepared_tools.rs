//! A task an agent prepared with `papote.call_agent` in mode `new` is the person's once they
//! send it (decided 2027-01-01): their own send of its first message lifts the bound recorded
//! at preparation, whole (the caller's inherited layers too), in the commit that saves that
//! message, so it has its own agent's tools. Sent first by an agent it stays bounded for good.
//! Until it is sent its Tools list shows it unbound. `start`, `nested` and `handoff` keep their
//! bounds ([`super::handoff_bound`], [`super::bound_recorded`]).

use super::World;
use super::agents::{Files, start_with};
use super::call_agent::call;
use super::call_start::Starter;
use super::handoff_bound::{agent, bound_names, handoff, names, offered, world_files};
use super::read_gate::{GatedStore, gated_engine};
use crate::agent_file::ToolFilter;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::Conversation;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::store::{ChangeSet, Store};
use crate::tool_bound::BoundAgent;
use serde_json::json;
use std::sync::Arc;

const PUSH: &str = "git.push";
const REQUEST: &str = "papote.request_tool";

/// [`world_files`] plus `courier` (`files.read`, `papote.call_agent`, `papote.send_message`)
/// and `closed` (narrow's tools, denying `papote.request_tool`), over an engine that hands the
/// turns it starts to the returned starter; a conversation of `starter` on Never ask.
pub(super) fn starting_world(starter: &str) -> (World, Arc<Files>, Arc<Starter>) {
    let (mut w, files) = world_files("assistant");
    files.0.lock().unwrap().extend([
        agent(
            "courier",
            "tools: [files.read, papote.call_agent, papote.send_message]\n",
        ),
        agent(
            "closed",
            "tools: [files.read, papote.call_agent]\ndisallowedTools: [papote.request_tool]\n",
        ),
    ]);
    let turns = Arc::new(Starter::default());
    w.engine = w
        .restarted()
        .with_agent_files(files.clone())
        .with_turn_starter(turns.clone());
    start_with(&mut w, starter);
    block_on(w.engine.choose(&w.conv, &never())).unwrap();
    (w, files, turns)
}

fn never() -> ChoicePatch {
    ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    }
}

fn conv(w: &World, id: &ConversationId) -> Conversation {
    block_on(w.store.conversation(id)).unwrap().unwrap()
}

/// The one conversation a call in `parent` prepared or started.
pub(super) fn made_by(w: &World, parent: &ConversationId) -> Conversation {
    let mut made: Vec<Conversation> = block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .filter(|c| {
            c.prepared_by
                .as_ref()
                .is_some_and(|by| &by.conversation == parent)
        })
        .collect();
    assert_eq!(made.len(), 1, "{made:?}");
    made.remove(0)
}

/// Has the world's agent prepare a conversation of `called` (mode `new`).
fn prepare(w: &World, called: &str) -> Conversation {
    w.provider
        .push_tool_call("p1", "papote__call_agent", call(called, "Push it.", "new"));
    w.provider.push_text("Prepared.");
    w.send("Prepare it.");
    made_by(w, &w.conv)
}

/// What the turn the person's message starts in `id` is offered, its answer pushed here.
fn sent_by_person(w: &World, id: &ConversationId) -> Vec<String> {
    w.provider.push_text("Here.");
    person_sends(w, id)
}

/// [`sent_by_person`] on the scripts the test pushed: what its last step was offered.
fn person_sends(w: &World, id: &ConversationId) -> Vec<String> {
    let run = block_on(w.engine.send(id, "Go.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    offered(w.provider.requests().last().unwrap())
}

/// What `agent` is offered in a conversation of its own, unbound, on Never ask.
fn own_tools(w: &World, agent: &str) -> Vec<String> {
    let patch = ChoicePatch {
        agent: Some(agent.into()),
        ..never()
    };
    let id = block_on(w.engine.create_conversation(Some(&w.slug), &patch))
        .unwrap()
        .id;
    sent_by_person(w, &id)
}

/// Drives the last turn handed to the starter, and what it was offered.
fn drive_started(w: &World, turns: &Starter) -> Vec<String> {
    w.provider.push_text("Here.");
    let run = turns.turns().last().cloned().unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    offered(w.provider.requests().last().unwrap())
}

#[test]
fn a_task_the_person_sends_has_its_own_agents_tools() {
    // `closed` denies `papote.request_tool`: the conversation has it all the same.
    for preparer in ["narrow", "closed"] {
        let (w, _, _) = starting_world(preparer);
        let c = prepare(&w, "helper");
        assert_eq!(bound_names(&c), names(&[preparer]), "recorded unsent");

        let tools = sent_by_person(&w, &c.id);
        assert!(tools.iter().any(|t| t == PUSH), "{preparer}: {tools:?}");
        assert!(tools.iter().any(|t| t == REQUEST), "{preparer}: {tools:?}");
        assert!(conv(&w, &c.id).tool_bound.is_empty(), "{preparer}");
        assert_eq!(tools, own_tools(&w, "helper"), "{preparer}");
    }
}

#[test]
fn the_persons_send_lifts_the_callers_inherited_bounds_too() {
    // narrow -> nested helper -> a new conversation of helper: both layers recorded.
    let (w, _, _) = starting_world("narrow");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("helper", "Prepare it.", "nested"),
    );
    w.provider.push_tool_call(
        "p1",
        "papote__call_agent",
        call("helper", "Push it.", "new"),
    );
    w.provider.push_text("Prepared.");
    w.provider.push_text("Done.");
    w.send("Have it prepared.");
    let nested = made_by(&w, &w.conv);
    assert_eq!(bound_names(&nested), names(&["helper"]));
    let layers = nested.tool_bound[0].tools.as_ref().unwrap();
    assert!(!layers.is_empty(), "narrow's layer is recorded");
    assert_eq!(sent_by_person(&w, &nested.id), own_tools(&w, "helper"));
    assert!(conv(&w, &nested.id).tool_bound.is_empty());

    // A caller whose conversation has a bound of its own.
    let (w, _, _) = starting_world("helper");
    let mut home = w.conversation();
    let narrow = ToolFilter::new(
        Some(names(&["files.read", "papote.call_agent"])),
        Vec::new(),
    );
    home.tool_bound = vec![BoundAgent::recorded("narrow", &narrow)];
    block_on(w.store.commit(ChangeSet {
        conversations: vec![home],
        ..Default::default()
    }))
    .unwrap();
    let c = prepare(&w, "helper");
    assert_eq!(bound_names(&c), names(&["narrow", "helper"]));
    assert_eq!(sent_by_person(&w, &c.id), own_tools(&w, "helper"));
    assert!(conv(&w, &c.id).tool_bound.is_empty());
}

#[test]
fn what_a_sent_task_starts_or_hands_over_is_bounded_by_it_alone() {
    let (w, _, turns) = starting_world("narrow");
    let c = prepare(&w, "helper");
    w.provider.push_tool_call(
        "s1",
        "papote__call_agent",
        call("helper", "Push it.", "start"),
    );
    w.provider.push_text("Started.");
    person_sends(&w, &c.id);
    let started = made_by(&w, &c.id);
    assert_eq!(bound_names(&started), names(&["helper"]), "not narrow");

    // A handoff inside the sent task still sets its bound (before the started one ends, whose
    // notice would start a turn here).
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("reviewer"));
    w.provider.push_text("Reviewing.");
    person_sends(&w, &c.id);
    assert_eq!(bound_names(&conv(&w, &c.id)), names(&["helper"]));

    let tools = drive_started(&w, &turns);
    assert!(tools.iter().any(|t| t == PUSH), "{tools:?}");
}

#[test]
fn a_task_an_agent_sends_first_stays_bounded_for_good() {
    let (w, _, turns) = starting_world("courier");
    let c = prepare(&w, "helper");
    w.provider.push_tool_call(
        "m1",
        "papote__send_message",
        json!({ "conversation": c.id.to_string(), "message": "Go on." }),
    );
    w.provider.push_text("Sent.");
    w.send("Send it.");
    let tools = drive_started(&w, &turns);
    assert!(tools.iter().any(|t| t == "files.read"), "{tools:?}");
    assert!(!tools.iter().any(|t| t == PUSH), "{tools:?}");
    assert_eq!(bound_names(&conv(&w, &c.id)), names(&["courier"]));
    let view = block_on(w.engine.conversation_tools(&c.id)).unwrap();
    assert_eq!(
        view.bound_by,
        names(&["courier"]),
        "the list shows it again"
    );

    // The person's later send lifts nothing.
    let tools = sent_by_person(&w, &c.id);
    assert!(!tools.iter().any(|t| t == PUSH), "{tools:?}");
    assert_eq!(bound_names(&conv(&w, &c.id)), names(&["courier"]));
}

#[test]
fn the_list_shows_a_task_unsent_unbound_and_what_the_person_removes_stays_removed() {
    let (w, _, _) = starting_world("narrow");
    let c = prepare(&w, "helper");
    let view = block_on(w.engine.conversation_tools(&c.id)).unwrap();
    assert!(view.bound_by.is_empty());
    let mine = own_tools(&w, "helper");
    let listed: Vec<String> = view.offered.iter().map(|t| t.name.clone()).collect();
    assert!(listed.iter().any(|t| t == PUSH), "{listed:?}");
    assert!(
        listed.iter().all(|t| mine.contains(t)),
        "{listed:?} / {mine:?}"
    );

    // `git.push` is one narrow lacks: its removal is recorded all the same.
    let remove = names(&[PUSH, "files.read"]);
    block_on(w.engine.set_conversation_tools(&c.id, &[], &remove, false)).unwrap();
    assert_eq!(conv(&w, &c.id).tool_changes.len(), 2);
    let tools = sent_by_person(&w, &c.id);
    assert!(
        !tools.iter().any(|t| t == PUSH || t == "files.read"),
        "{tools:?}"
    );
    assert!(tools.iter().any(|t| t == REQUEST), "{tools:?}");
}

#[test]
fn a_first_send_whose_save_fails_leaves_the_bound() {
    let (w, files, _) = starting_world("narrow");
    let c = prepare(&w, "helper");
    let gated = GatedStore::over(&w.store);
    let failing = gated_engine(&w, gated.clone()).with_agent_files(files);
    gated.fail_saving_messages_of(&c.id);
    assert!(block_on(failing.send(&c.id, "Go.")).is_err());
    let after = conv(&w, &c.id);
    assert_eq!(after.message_count, 0);
    assert_eq!(bound_names(&after), names(&["narrow"]));

    let tools = sent_by_person(&w, &c.id);
    assert!(tools.iter().any(|t| t == PUSH), "{tools:?}");
    assert!(conv(&w, &c.id).tool_bound.is_empty());
}
