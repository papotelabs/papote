//! An outside agent's stream out of the usual order: a step that starts before the last one
//! ended, the end of the turn while a call it asked for waits, and a result the agent made itself
//! before its step ended; and a plan report, saved with the time the core saved it.

use super::outside::cc;
use super::outside_fake::Do;
use crate::message::{Block, MessageStatus, Role};
use serde_json::json;

#[test]
fn a_step_started_before_the_last_ended_closes_the_last_one() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("First"),
        Do::Step,
        Do::Text("Second"),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Go");
    let answers: Vec<MessageStatus> = w
        .messages()
        .iter()
        .filter(|m| m.role == Role::Assistant)
        .map(|m| m.status)
        .collect();
    assert_eq!(answers, [MessageStatus::Complete, MessageStatus::Complete]);
}

#[test]
fn a_plan_report_is_saved_with_the_time_the_core_saved_it() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Plan("allowed"),
        Do::Finish,
    ]);
    w.send("Go");
    let conv = w.conversation();
    let plan = conv.outside_session.and_then(|s| s.plan);
    let plan = plan.unwrap_or_else(|| panic!("no plan saved"));
    assert_eq!(plan.status, "allowed");
    // From the engine's clock, not the agent: never earlier than the conversation's creation.
    assert!(
        plan.reported_at.is_some_and(|at| at >= conv.created_at),
        "{plan:?}"
    );
}

#[test]
fn a_result_the_agent_made_before_its_step_ended_is_recorded_with_the_step() {
    // Claude Code refuses a name it does not list as soon as the call's block is whole.
    let w = cc();
    let refused = "<tool_use_error>Error: No such tool available:                    mcp__papote__papote__read_conversation</tool_use_error>";
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__read_conversation", json!({})),
        Do::Refused("t1", refused),
        Do::EndStep,
        Do::Step,
        Do::Text("It is not there."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Read the other one");
    let roles: Vec<Role> = w.messages().iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [Role::User, Role::Assistant, Role::Tool, Role::Assistant]
    );
    let tool = &w.messages()[2];
    assert!(
        matches!(&tool.blocks[..], [Block::ToolResult { content, is_error: true, .. }]
        if content == refused)
    );
}

#[test]
fn a_call_still_queued_when_the_agent_finishes_is_answered_and_recorded() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__rename", json!({"title": "Renamed"})),
        // Asked while the step is open: queued until it ends, which it never does.
        Do::Ask("t1"),
        Do::Finish,
    ]);
    w.send("Rename it");
    let replies = w.agent.replies();
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0].0, "t1");
    assert!(replies[0].2, "it did not run: an error");
    let results: Vec<bool> = w
        .messages()
        .iter()
        .flat_map(|m| m.blocks.clone())
        .filter_map(|b| match b {
            Block::ToolResult { is_error, .. } => Some(is_error),
            _ => None,
        })
        .collect();
    assert_eq!(results, [true], "the history holds a result for the call");
}

#[test]
fn the_notes_for_the_next_step_outlive_a_start_that_fails() {
    use crate::card::{CardAnswer, TurnFailedChoice};
    use crate::fakes::block_on;
    use crate::provider::{ProviderError, ProviderErrorKind};

    let w = cc();
    let note = "Allowed once for this turn: https://h.org. You may retry.";
    w.engine
        .permits()
        .notes
        .entry(w.conv.clone())
        .or_default()
        .push(note.into());
    w.agent
        .start_fails
        .lock()
        .unwrap()
        .push_back(ProviderError::new(
            ProviderErrorKind::RateLimit,
            "slow down",
        ));
    w.send("Go");
    assert!(w.agent.requests()[0].prompt.contains(note));

    // The start failed: the agent never read them, so the retry's start carries them again.
    w.agent.script(vec![Do::Start("claude-ran"), Do::Finish]);
    let card = w.pending_card();
    let retry = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Retry,
        provider: None,
        model: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &retry))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].prompt.contains(note), "{}", requests[1].prompt);
    // Started: they are sent once.
    assert!(!w.engine.permits().notes.contains_key(&w.conv));
}
