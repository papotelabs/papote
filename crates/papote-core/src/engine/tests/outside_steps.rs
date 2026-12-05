//! An outside agent's stream out of the usual order: a step that starts before the last one
//! ended, and the end of the turn while a call it asked for waits; and a plan report, saved with
//! the time the core saved it.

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
