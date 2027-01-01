//! A handoff never widens the caller's tools (decision 7 of the 2026-12-05 review, wiki: Agent
//! protocol › Calling another agent): the handed-over turn is offered, and may call, only the
//! tools its new agent and every agent it was handed over from all have, until it ends, across
//! a wait on a card, and a nested run inside it is bounded by that again.

use super::World;
use super::agents::{Files, file, start_with, tool, with_agents};
use super::ask_input;
use super::confirm_notify::result_of;
use crate::card::{CardAnswer, QuestionAnswer};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::provider::ModelRequest;
use crate::tools::dotted_name;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn handoff(agent: &str) -> Value {
    json!({ "agent": agent, "task": "Take it from here.", "mode": "handoff" })
}

/// An agent file of `name` in the workspace, `tools` its front matter's tool line (or none).
pub(super) fn agent(name: &str, tools: &str) -> crate::agent_file::AgentText {
    file(
        &format!(".papote/agents/{name}.md"),
        &format!("---\nname: {name}\ndescription: Works.\n{tools}---\nWork."),
    )
}

/// `with_agents` (with `reviewer`: `files.read`, `papote.guide`) plus `helper` (every tool),
/// `narrow` (`files.read`, `papote.call_agent`), `first` (`files.read`, `git.push`,
/// `papote.call_agent`) and `middle` (`git.*`, `papote.call_agent`); the plugins offer
/// `files.read` and `git.push`; a conversation of `starter` that never asks. Also the agent
/// files, to change.
pub(super) fn world_files(starter: &str) -> (World, Arc<Files>) {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().extend([
        agent("helper", ""),
        agent("narrow", "tools: [files.read, papote.call_agent]\n"),
        agent(
            "first",
            "tools: [files.read, git.push, papote.call_agent]\n",
        ),
        agent("middle", "tools: [git.*, papote.call_agent]\n"),
    ]);
    w.plugins
        .set_tools(vec![tool("files__read"), tool("git__push")]);
    start_with(&mut w, starter);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    (w, files)
}

/// [`world_files`] without the files.
pub(super) fn world(starter: &str) -> World {
    world_files(starter).0
}

pub(super) fn offered(request: &ModelRequest) -> Vec<String> {
    let mut names: Vec<String> = request.tools.iter().map(|t| dotted_name(&t.name)).collect();
    names.sort();
    names
}

pub(super) fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|n| (*n).to_owned()).collect()
}

/// The names of the agents bounding `conv`'s tools.
pub(super) fn bound_names(conv: &crate::conversation::Conversation) -> Vec<String> {
    conv.tool_bound.iter().map(|b| b.agent.clone()).collect()
}

#[test]
fn a_handoff_to_a_wider_agent_cannot_use_the_tool_its_caller_lacks() {
    let w = world("narrow");
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("helper"));
    w.provider.push_tool_call("g1", "git__push", json!({}));
    w.provider.push_text("Could not push.");
    let run = w.send("Push it.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().agent, "helper");
    assert_eq!(w.turn(&run).handed_from, names(&["narrow"]));
    let requests = w.provider.requests();
    assert_eq!(
        offered(&requests[1]),
        names(&[
            "files.read",
            "papote.ask",
            "papote.call_agent",
            // What goes with `papote.call_agent`: the tools that control what it starts.
            "papote.close_conversation",
            "papote.confirm",
            "papote.list_conversations",
            "papote.notify",
            // Offered to narrow too, though its list does not name it.
            "papote.request_tool",
            "papote.stop_conversation",
            "papote.wait_conversation"
        ]),
        "helper's every tool, bounded by narrow's"
    );
    // A tool the agent is not offered answers `unknown tool` (Agent protocol › Tools).
    assert!(w.plugins.calls().is_empty(), "never reached the plugin");
    let (text, is_error) = result_of(&w, "g1");
    assert!(is_error);
    assert!(
        text.ends_with("The agent that called you does not have it either."),
        "{text}"
    );
}

#[test]
fn a_handoff_to_a_narrower_agent_keeps_its_own_tools() {
    let w = world("assistant");
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("reviewer"));
    w.provider.push_text("Reviewing.");
    w.send("Review it.");

    let requests = w.provider.requests();
    assert_eq!(
        offered(&requests[1]),
        names(&[
            "files.read",
            "papote.ask",
            "papote.confirm",
            "papote.guide",
            "papote.notify",
            "papote.request_tool"
        ])
    );
}

#[test]
fn a_second_handoff_is_bounded_by_every_agent_the_turn_left() {
    let w = world("first");
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("middle"));
    w.provider
        .push_tool_call("h2", "papote__call_agent", handoff("helper"));
    w.provider.push_text("Done.");
    let run = w.send("Ship it.");

    assert_eq!(w.conversation().agent, "helper");
    assert_eq!(w.turn(&run).handed_from, names(&["first", "middle"]));
    let requests = w.provider.requests();
    // first ∩ middle: `files.read` is first's only, nothing of git but `git.push` is first's.
    let bound = names(&[
        "git.push",
        "papote.ask",
        "papote.call_agent",
        "papote.close_conversation",
        "papote.confirm",
        "papote.list_conversations",
        "papote.notify",
        "papote.request_tool",
        "papote.stop_conversation",
        "papote.wait_conversation",
    ]);
    assert_eq!(offered(&requests[1]), bound, "middle within first");
    assert_eq!(
        offered(&requests[2]),
        bound,
        "helper within first and middle"
    );
}

#[test]
fn a_nested_run_after_a_handoff_is_bounded_by_the_agent_handed_from() {
    let w = world("narrow");
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("helper"));
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        json!({ "agent": "reviewer", "task": "Review main.rs.", "mode": "nested" }),
    );
    w.provider.push_text("Looks fine.");
    w.provider.push_text("Reviewed.");
    w.send("Review main.rs.");

    let requests = w.provider.requests();
    assert_eq!(requests.len(), 4);
    // The reviewer's own `papote.guide` is cut: narrow lacks it. `papote.request_tool` is
    // offered to every agent of the chain, none denying it.
    assert_eq!(
        offered(&requests[2]),
        names(&[
            "files.read",
            "papote.ask",
            "papote.confirm",
            "papote.notify",
            "papote.request_tool"
        ])
    );
}

#[test]
fn the_bound_outlives_the_turn_and_holds_on_the_next_one() {
    let w = world("narrow");
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("helper"));
    w.provider.push_text("Handed over.");
    w.send("Push it.");
    assert_eq!(bound_names(&w.conversation()), names(&["narrow"]));

    w.provider.push_text("Still within narrow.");
    w.send("And again.");
    let requests = w.provider.requests();
    let last = requests.last().unwrap();
    assert!(
        !offered(last).contains(&"git.push".to_owned()),
        "{:?}",
        offered(last)
    );
}

/// Recorded at preparation: it holds unless the person sends the task themselves
/// ([`super::prepared_tools`]).
#[test]
fn a_conversation_a_call_prepares_records_its_callers_bound() {
    let w = world("narrow");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        json!({ "agent": "helper", "task": "Push it.", "mode": "new" }),
    );
    w.provider.push_text("Prepared.");
    w.send("Prepare it.");
    let made = block_on(w.engine.conversations_snapshot()).unwrap();
    let prepared: Vec<_> = made
        .conversations
        .into_values()
        .flatten()
        .filter(|c| c.prepared_by.is_some())
        .collect();
    assert_eq!(prepared.len(), 1);
    assert_eq!(bound_names(&prepared[0]), names(&["narrow"]));
}

#[test]
fn the_bound_holds_after_a_card_resumes_the_handed_over_turn() {
    let w = world("narrow");
    w.provider
        .push_tool_call("h1", "papote__call_agent", handoff("helper"));
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    w.provider.push_text("SQLite, then.");
    let run = w.send("Choose a database.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);

    let card = w.pending_card();
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    let resumed = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let requests = w.provider.requests();
    let last = requests.last().unwrap();
    assert!(
        !offered(last).contains(&"git.push".to_owned()),
        "{:?}",
        offered(last)
    );
}
