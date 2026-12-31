//! A conversation that started another is served `papote.read_conversation` and
//! `papote.send_message` for the conversations it started only ([`crate::tools::STARTED_ONLY`]).
//! A call of either on any other conversation answers that the tool is not available and that
//! `papote.request_tool` adds it; the request must then add it, not answer "already available"
//! (seen in a Claude Code conversation that had started one: both answers, in a loop).

use super::call_start::{started_and_done, world};
use super::confirm_notify::result_of;
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::request_tool::request;
use super::request_tool_outside::{listed, reply_to};
use super::send_message::{SEND, idle_target, send_to};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::conversation_tools::{ToolAction, ToolChanger};
use crate::fakes::block_on;
use crate::request_tool::added_text;
use serde_json::json;

const READ: &str = "papote.read_conversation";

#[test]
fn a_tool_served_for_started_conversations_only_can_be_requested_for_the_others() {
    let (mut w, starter) = world("assistant", "never");
    let (_, child) = started_and_done(&w, &starter);
    let other = idle_target(&mut w);
    let read = |c: &crate::ids::ConversationId| json!({ "conversation": c.to_string() });
    w.provider
        .push_tool_call("r0", "papote__read_conversation", read(&child));
    w.provider
        .push_tool_call("r1", "papote__read_conversation", read(&other));
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&other));
    w.provider
        .push_tool_call("q1", "papote__request_tool", request(READ));
    w.provider
        .push_tool_call("q2", "papote__request_tool", request(SEND));
    w.provider.push_text("Added.");
    w.send("Read the other one.");

    let (text, is_error) = result_of(&w, "r0");
    assert!(!is_error, "its own started conversation: {text}");
    for (call, tool) in [("r1", READ), ("s1", SEND)] {
        let (text, is_error) = result_of(&w, call);
        assert_eq!(
            (text.as_str(), is_error),
            (
                format!(
                    "{tool} exists but is not available to this conversation. \
                     papote__request_tool adds it at once at your approval level."
                )
                .as_str(),
                true
            ),
            "{call}"
        );
    }
    // What the refusal promised: added, never "already available".
    assert_eq!(result_of(&w, "q1"), (added_text(READ, false), false));
    assert_eq!(result_of(&w, "q2"), (added_text(SEND, false), false));
    let changes = w.conversation().tool_changes;
    let added: Vec<_> = changes
        .iter()
        .map(|c| (c.tool.as_str(), c.action, c.by))
        .collect();
    assert_eq!(
        added,
        [
            (READ, ToolAction::Add, ToolChanger::Agent),
            (SEND, ToolAction::Add, ToolChanger::Agent)
        ]
    );

    // From then on, the other conversation too.
    w.provider
        .push_tool_call("r2", "papote__read_conversation", read(&other));
    w.provider.push_text("Read it.");
    w.send("Now read it.");
    let (text, is_error) = result_of(&w, "r2");
    assert!(!is_error && text.contains("Build the docs."), "{text}");
}

#[test]
fn on_claude_code_the_added_tool_works_on_another_conversation_in_the_same_segment() {
    // The Assistant on Claude Code, on a level that never asks, in a conversation that has
    // started one: listed `papote.read_conversation` for it from the first segment.
    let w = world_cc();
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
        Do::Call("t1", "papote__read_conversation", read.clone()),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Step,
        Do::Call("t2", "papote__request_tool", request(READ)),
        Do::EndStep,
        Do::Ask("t2"),
        Do::Step,
        Do::Call("t3", "papote__read_conversation", read),
        Do::EndStep,
        Do::Ask("t3"),
        Do::Step,
        Do::Text("Read it."),
        Do::EndStep,
        Do::Finish,
    ]);
    let run = w.send("Read the other one.");

    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    assert!(listed(&w.agent.requests()[0]).contains(&READ.to_owned()));
    let (text, is_error) = reply_to(&w, "t1").unwrap();
    assert!(
        is_error && text.ends_with("papote__request_tool adds it at once at your approval level."),
        "{text}"
    );
    assert_eq!(reply_to(&w, "t2"), Some((added_text(READ, false), false)));
    let (text, is_error) = reply_to(&w, "t3").unwrap();
    assert!(!is_error, "{text}");
    assert_eq!(w.agent.requests().len(), 1, "the list did not change");
}

/// [`cc`] on *Never ask*, its conversation having started one.
fn world_cc() -> Cc {
    let w = cc();
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w.engine.started.note(&w.conv, true);
    w
}
