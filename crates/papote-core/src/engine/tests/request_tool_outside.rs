//! `papote.request_tool` and the live layer on an outside agent (Claude Code), over the fake
//! agent (wiki: Agent protocol › Tools of a conversation, the Claude Code row): a segment's
//! list is fixed when it starts, so a granted request ends the segment, as a handoff does, and
//! the next one, in the same turn, lists the tool; a tool the person adds while a segment runs
//! is listed from the next message.

use super::both;
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::request_tool::request;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::conversation_tools::{ToolChanger, ToolsApply};
use crate::fakes::block_on;
use crate::outside::{SegmentRequest, SessionStart};
use crate::tools::dotted_name;
use serde_json::json;
use std::sync::atomic::Ordering;

const READ: &str = "papote.read_conversation";

/// The Assistant (every tool but those offered by name only, `papote.read_conversation`
/// among them) on a level that never asks: a medium tool is added at once.
fn world() -> Cc {
    let w = cc();
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

/// What the segment's endpoint lists in `tools/list` (`Route.tools`), dotted.
pub(super) fn listed(request: &SegmentRequest) -> Vec<String> {
    request.tools.iter().map(|t| dotted_name(&t.name)).collect()
}

pub(super) fn reply_to(w: &Cc, call: &str) -> Option<(String, bool)> {
    w.agent
        .replies()
        .into_iter()
        .find(|(id, _, _)| id == call)
        .map(|(_, text, is_error)| (text, is_error))
}

#[test]
fn a_granted_request_ends_the_segment_and_the_next_one_lists_the_tool() {
    let w = world();
    let slug = w.conversation().workspace.unwrap();
    let other = block_on(
        w.engine
            .create_conversation(Some(&slug), &Default::default()),
    )
    .unwrap()
    .id;
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__request_tool", request(READ)),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    w.agent.script(vec![
        Do::Step,
        Do::Call(
            "t2",
            "papote__read_conversation",
            json!({ "conversation": other.to_string() }),
        ),
        Do::EndStep,
        Do::Ask("t2"),
        Do::Step,
        Do::Text("Read it."),
        Do::EndStep,
        Do::Finish,
    ]);
    let run = w.send("Check the writer's report.");

    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "a second segment, in the same turn");
    assert!(!listed(&requests[0]).contains(&READ.to_owned()));
    assert!(listed(&requests[1]).contains(&READ.to_owned()));
    assert_eq!(
        w.agent.killed.load(Ordering::SeqCst),
        1,
        "the first segment ends there"
    );
    assert_eq!(reply_to(&w, "t1"), None, "held, as a handoff's result");
    // The next segment resumes the session and reads the result from Papote's record.
    assert_eq!(requests[1].session, SessionStart::Resume("s-1".into()));
    assert!(
        requests[1]
            .prompt
            .contains("- papote.request_tool (call t1): result: Added: papote.read_conversation."),
        "{}",
        requests[1].prompt
    );
    let (text, is_error) = reply_to(&w, "t2").unwrap();
    assert!(!is_error, "{text}");
    let changes = w.conversation().tool_changes;
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (changes[0].tool.as_str(), changes[0].by),
        (READ, ToolChanger::Agent)
    );
}

#[test]
fn a_call_of_a_tool_not_granted_gets_the_named_error() {
    let w = world();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call(
            "t1",
            "papote__read_conversation",
            json!({ "conversation": "c_1" }),
        ),
        Do::Call("t2", "papote__no_such_tool", json!({})),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Ask("t2"),
        Do::Step,
        Do::Text("Noted."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Read the other one.");

    assert_eq!(
        reply_to(&w, "t1"),
        Some((
            "papote.read_conversation exists but is not available to this conversation. \
             papote__request_tool adds it at once at your approval level."
                .into(),
            true
        ))
    );
    assert_eq!(
        reply_to(&w, "t2"),
        Some(("unknown tool: papote.no_such_tool".into(), true))
    );
    assert_eq!(w.agent.requests().len(), 1, "an error ends no segment");
}

#[test]
fn a_tool_the_person_adds_while_a_segment_runs_is_listed_from_the_next_message() {
    let w = world();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Looking."),
        Do::EndStep,
        // The person's add gets in here.
        Do::Yield,
        Do::Step,
        Do::Text("Done."),
        Do::EndStep,
        Do::Finish,
    ]);
    let run = block_on(w.engine.send(&w.conv, "Look around.")).unwrap();
    let (driven, view) = both(
        w.engine.drive(&run),
        w.engine
            .set_conversation_tools(&w.conv, &[READ.into()], &[], false),
    );
    driven.unwrap();
    let view = view.unwrap();
    assert!(view.offered.iter().any(|e| e.name == READ));
    assert_eq!(view.applies, ToolsApply::NextMessage);
    assert_eq!(w.agent.requests().len(), 1, "the segment was not ended");
    assert!(!listed(&w.agent.requests()[0]).contains(&READ.to_owned()));
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
    let changes = w.conversation().tool_changes;
    assert_eq!(changes.len(), 1, "kept with the turn");
    assert_eq!(changes[0].by, ToolChanger::Person);

    w.agent
        .script(vec![Do::Step, Do::Text("Ok."), Do::EndStep, Do::Finish]);
    w.send("And now?");
    assert!(listed(&w.agent.requests()[1]).contains(&READ.to_owned()));
}

#[test]
fn a_call_id_reused_in_a_later_turn_is_not_the_earlier_request() {
    let w = world();
    let slug = w.conversation().workspace.unwrap();
    let other = block_on(
        w.engine
            .create_conversation(Some(&slug), &Default::default()),
    )
    .unwrap()
    .id;
    let read = json!({ "conversation": other.to_string() });
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__request_tool", request(READ)),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    w.agent
        .script(vec![Do::Step, Do::Text("Added."), Do::EndStep, Do::Finish]);
    w.send("Get the reading tool.");
    let (requests, killed) = (
        w.agent.requests().len(),
        w.agent.killed.load(Ordering::SeqCst),
    );

    // The agent reuses `t1` in the next turn, for a plain call of the tool it was given.
    w.agent.script(vec![
        Do::Step,
        Do::Call("t1", "papote__read_conversation", read),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Step,
        Do::Text("Read it."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Now read the other one.");

    let (text, is_error) = reply_to(&w, "t1").unwrap();
    assert!(!is_error, "{text}");
    assert_eq!(
        w.agent.requests().len(),
        requests + 1,
        "one segment, not two"
    );
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), killed, "none ended");
}
