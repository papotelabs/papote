//! `papote.set_conversation_state`: another conversation of the workspace is reopened, marked
//! done or ended by id, by the rules of the person's own change; refused for the calling
//! conversation, while a turn runs or a card waits there, for another workspace's and an
//! unknown id, and outside any workspace; medium, and offered only where an agent's file names
//! it.

use super::agents::{Files, file, start_with, with_agents};
use super::confirm_notify::result_of;
use super::request_tool::offered;
use super::tag_other::{new_conversation, other_workspace, result_in, saved, seed};
use super::{World, ask_input, world};
use crate::agent_file::ToolFilter;
use crate::conversation::ConversationState::{Done, Ended, NeedsYou, Working, YourTurn};
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::permission_items::{Item, RiskSizes, Size};
use crate::set_conversation_state::{SELF_REFUSED, SET_CONVERSATION_STATE};
use crate::tools::offered_to;
use serde_json::{Value, json};
use std::sync::Arc;

const UNKNOWN: &str = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";

/// A world whose workspace has the agents `named` (its file names `tool` alone), `globber`
/// (`papote.*`) and `helper` (every tool); none is started yet ([`start_with`]).
pub(super) fn agents_naming(tool: &str) -> (World, Arc<Files>) {
    let (w, files) = with_agents();
    let agent_file = |name: &str, tools: &str| {
        file(
            &format!(".papote/agents/{name}.md"),
            &format!("---\nname: {name}\ndescription: Works.\n{tools}---\nWork."),
        )
    };
    files.0.lock().unwrap().extend([
        agent_file("named", &format!("tools: [{tool}]\n")),
        agent_file("globber", "tools: [papote.*]\n"),
        agent_file("helper", ""),
    ]);
    (w, files)
}

/// A conversation of the agent `agent` of [`agents_naming`] the tool.
fn world_of(agent: &str) -> World {
    let (mut w, _) = agents_naming(SET_CONVERSATION_STATE);
    start_with(&mut w, agent);
    w
}

fn set(w: &World, call: &str, id: &ConversationId, state: &str) {
    set_with(
        w,
        call,
        json!({ "conversation": id.to_string(), "state": state }),
    );
}

fn set_with(w: &World, call: &str, input: Value) {
    w.provider
        .push_tool_call(call, "papote__set_conversation_state", input);
}

/// Another conversation of the world's workspace, titled `title`.
pub(super) fn another(w: &World, title: &str) -> ConversationId {
    let other = new_conversation(w, Some(&w.slug));
    seed(w, &other, title, &[]);
    other
}

#[test]
fn it_marks_done_ends_and_reopens_an_unrelated_conversation() {
    let w = world_of("named");
    let other = another(&w, "Fix the runner");
    set(&w, "t1", &other, "done");
    set(&w, "t2", &other, "your-turn");
    set(&w, "t3", &other, "ended");
    set(&w, "t4", &other, "your-turn");
    w.provider.push_text("Changed.");
    w.send("Change it.");

    for (call, state) in [
        ("t1", "done"),
        ("t2", "your-turn"),
        ("t3", "ended"),
        ("t4", "your-turn"),
    ] {
        assert_eq!(
            result_in(&w, &w.conv, call),
            (
                format!("{other}: title: Fix the runner; state: {state}"),
                false
            ),
            "{call}"
        );
    }
    assert_eq!(saved(&w, &other).state, YourTurn);
    // The calling conversation is untouched: its own turn ended as any other.
    assert_eq!(w.conversation().state, YourTurn);
}

#[test]
fn the_change_is_saved_and_the_same_state_changes_nothing() {
    let w = world_of("named");
    let other = another(&w, "Kept");
    set(&w, "t1", &other, "ended");
    w.provider.push_text("Ended.");
    w.send("End it.");
    let ended = saved(&w, &other);
    assert_eq!(ended.state, Ended);

    w.clock.advance(1_000);
    set(&w, "t2", &other, "ended");
    // An ended conversation is reopened, not marked done.
    set(&w, "t3", &other, "done");
    w.provider.push_text("Nothing.");
    w.send("Again.");

    assert_eq!(
        result_in(&w, &w.conv, "t2"),
        (format!("{other}: title: Kept; state: ended"), false)
    );
    let (text, is_error) = result_in(&w, &w.conv, "t3");
    assert!(is_error && text.starts_with("refused: an ended"), "{text}");
    assert_eq!(saved(&w, &other), ended, "neither call changed it");
}

#[test]
fn it_is_refused_while_a_turn_runs_or_a_card_waits_there() {
    let w = world_of("named");
    let working = another(&w, "Working");
    let waiting = another(&w, "Waiting");
    w.provider
        .push_tool_call("ask_1", "papote__ask", ask_input());
    let asked = block_on(w.engine.send(&waiting, "Pick one.")).unwrap();
    block_on(w.engine.drive(&asked)).unwrap();
    assert_eq!(saved(&w, &waiting).state, NeedsYou);
    block_on(w.engine.send(&working, "Hi.")).unwrap();
    assert_eq!(saved(&w, &working).state, Working);

    for (i, state) in ["done", "ended", "your-turn"].iter().enumerate() {
        set(&w, &format!("run_{i}"), &working, state);
        set(&w, &format!("card_{i}"), &waiting, state);
    }
    w.provider.push_text("Refused.");
    w.send("Change them.");

    for i in 0..3 {
        let (text, is_error) = result_in(&w, &w.conv, &format!("run_{i}"));
        assert!(
            is_error && text.starts_with("refused: a turn is running"),
            "{text}"
        );
        let (text, is_error) = result_in(&w, &w.conv, &format!("card_{i}"));
        assert!(
            is_error && text.starts_with("refused: a card waits"),
            "{text}"
        );
    }
    assert_eq!(saved(&w, &working).state, Working);
    assert_eq!(saved(&w, &waiting).state, NeedsYou);
}

#[test]
fn the_calling_conversation_is_refused() {
    let w = world_of("named");
    for (call, state) in [("t1", "done"), ("t2", "ended"), ("t3", "your-turn")] {
        set(&w, call, &w.conv, state);
    }
    w.provider.push_text("Refused.");
    w.send("End yourself.");

    for call in ["t1", "t2", "t3"] {
        assert_eq!(result_of(&w, call), (SELF_REFUSED.to_owned(), true));
    }
    assert_eq!(w.conversation().state, YourTurn);
}

#[test]
fn another_workspaces_and_unknown_conversations_are_refused_as_unknown() {
    let w = world_of("named");
    let elsewhere = new_conversation(&w, Some(&other_workspace(&w)));
    let outside = new_conversation(&w, None);
    let ids = [
        ("t1", elsewhere.to_string()),
        ("t2", outside.to_string()),
        ("t3", UNKNOWN.to_owned()),
    ];
    for (call, id) in &ids {
        set_with(&w, call, json!({ "conversation": id, "state": "ended" }));
    }
    w.provider.push_text("Refused.");
    w.send("End them.");

    for (call, id) in &ids {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(is_error, "{call}: {text}");
        assert!(
            text.starts_with(&format!(
                "unknown conversation {id}: this workspace has none"
            )),
            "{call}: {text}"
        );
    }
    for other in [&elsewhere, &outside] {
        assert_eq!(saved(&w, other).state, YourTurn);
    }
}

#[test]
fn a_badly_formed_call_is_refused() {
    let w = world_of("named");
    let other = another(&w, "Kept");
    let id = other.to_string();
    set_with(&w, "t1", json!({ "conversation": id }));
    set_with(&w, "t2", json!({ "conversation": id, "state": "working" }));
    set_with(&w, "t3", json!({ "state": "done" }));
    set_with(
        &w,
        "t4",
        json!({ "conversation": "not-an-id", "state": "done" }),
    );
    w.provider.push_text("Refused.");
    w.send("Change it.");

    for call in ["t1", "t2", "t3", "t4"] {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(
            is_error && text.contains("invalid params"),
            "{call}: {text}"
        );
    }
    assert_eq!(saved(&w, &other).state, YourTurn);
}

#[test]
fn outside_any_workspace_it_is_not_offered_nor_served() {
    let w = world();
    let home = new_conversation(&w, None);
    let other = new_conversation(&w, None);
    set(&w, "t1", &other, "done");
    w.provider.push_text("Done.");
    let run = block_on(w.engine.send(&home, "Change it.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    assert!(result_in(&w, &home, "t1").1);
    assert!(!offered(&w.provider.requests()[0]).contains(&SET_CONVERSATION_STATE.to_owned()));
    assert_eq!(saved(&w, &other).state, YourTurn);
}

#[test]
fn it_is_medium_and_offered_only_where_the_agents_file_names_it() {
    let sizes = RiskSizes::shipped();
    let size = |t: &str| sizes.size_of(&Item::parse(t).unwrap());
    assert_eq!(size("tool:papote.set_conversation_state"), Size::Medium);
    assert_eq!(size("tool.add:papote.set_conversation_state"), Size::Medium);
    // A table saved before the tool shipped has no row for it: Papote's size stands.
    let old = RiskSizes::empty();
    let item = Item::parse("tool:papote.set_conversation_state").unwrap();
    assert_eq!(old.size_of(&item), Size::Medium);

    let filter = |tools: Option<&[&str]>| {
        let tools = tools.map(|t| t.iter().map(|s| (*s).to_owned()).collect());
        ToolFilter::new(tools, Vec::new())
    };
    assert!(!offered_to(&filter(None), SET_CONVERSATION_STATE));
    assert!(!offered_to(
        &filter(Some(&["papote.*"])),
        SET_CONVERSATION_STATE
    ));
    assert!(offered_to(
        &filter(Some(&[SET_CONVERSATION_STATE])),
        SET_CONVERSATION_STATE
    ));

    for (agent, has) in [("globber", false), ("helper", false), ("named", true)] {
        let w = world_of(agent);
        let other = another(&w, "Other");
        set(&w, "t1", &other, "done");
        w.provider.push_text("Done.");
        w.send("Go.");
        let requests = w.provider.requests();
        assert_eq!(
            offered(&requests[0]).contains(&SET_CONVERSATION_STATE.to_owned()),
            has,
            "{agent}"
        );
        let (text, is_error) = result_of(&w, "t1");
        assert_eq!(is_error, !has, "{agent}: {text}");
        let expected = if has { Done } else { YourTurn };
        assert_eq!(saved(&w, &other).state, expected, "{agent}");
    }
}
