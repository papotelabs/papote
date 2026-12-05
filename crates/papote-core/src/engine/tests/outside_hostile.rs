//! An outside agent that reports out of turn: text before any step, a call reported twice, a
//! step ended that never started, a stream that stops without finishing, and a session lost
//! after a step ran. Papote's record stays whole and the turn ends on a card, never a hang.

use super::outside::cc;
use super::outside_fake::Do;
use crate::card::{CardBody, TurnFailedReason};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::message::{Block, Role};
use serde_json::json;

fn turn_failed(w: &super::outside::Cc) -> (TurnFailedReason, String) {
    match w.pending_card().body {
        CardBody::TurnFailed(data) => (data.reason, data.message),
        other => panic!("{other:?}"),
    }
}

#[test]
fn model_events_outside_a_step_are_dropped() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Text("Before any step"),
        Do::Call("t0", "papote__rename", json!({ "title": "x" })),
        Do::EndStep,
        Do::Step,
        Do::Text("Inside"),
        Do::EndStep,
        Do::Text("After the step"),
        Do::Finish,
    ]);
    let run = w.send("Go");
    let answers: Vec<Vec<Block>> = w
        .messages()
        .into_iter()
        .filter(|m| m.role == Role::Assistant)
        .map(|m| m.blocks)
        .collect();
    assert_eq!(
        answers,
        [vec![Block::Text {
            text: "Inside".into()
        }]]
    );
    let turn = block_on(w.engine.ports.store.turn(&run)).unwrap().unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    assert_eq!(turn.steps, 1);
}

#[test]
fn a_call_reported_twice_in_a_step_is_kept_once() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__rename", json!({ "title": "A" })),
        Do::Call("t1", "papote__rename", json!({ "title": "B" })),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Rename it");
    let calls: Vec<String> = w
        .messages()
        .iter()
        .flat_map(|m| {
            m.tool_calls()
                .map(|(id, _, _)| id.0.clone())
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(calls, ["t1"]);
}

#[test]
fn a_stream_that_ends_without_finishing_fails_the_turn() {
    let w = cc();
    w.agent
        .script(vec![Do::Start("claude-ran"), Do::Step, Do::Text("Half")]);
    w.send("Hi");
    let (reason, message) = turn_failed(&w);
    assert_eq!(reason, TurnFailedReason::ProviderUnavailable);
    assert!(message.contains("ended without a result"), "{message}");
    // The cut-off step keeps no text.
    let last = w.messages().into_iter().last().unwrap();
    assert!(last.blocks.is_empty(), "{last:?}");
}

#[test]
fn an_empty_segment_fails_the_turn_rather_than_hanging() {
    let w = cc();
    w.agent.script(vec![]);
    w.send("Hi");
    assert_eq!(turn_failed(&w).0, TurnFailedReason::ProviderUnavailable);
}

#[test]
fn a_session_lost_after_a_step_ran_fails_instead_of_replaying() {
    // Replacing the session would run the step's tools again: a lost session is replaced only
    // before any step.
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("One"),
        Do::EndStep,
        Do::Lost,
    ]);
    w.send("Go");
    let (reason, message) = turn_failed(&w);
    assert_eq!(reason, TurnFailedReason::Other);
    assert!(
        message.contains("lost this conversation's session"),
        "{message}"
    );
    assert_eq!(w.agent.requests().len(), 1, "no second segment");
}

#[test]
fn a_session_lost_twice_before_any_step_fails_after_one_replacement() {
    let w = cc();
    w.agent.script(vec![Do::Lost]);
    w.agent.script(vec![Do::Lost]);
    w.send("Go");
    let (_, message) = turn_failed(&w);
    assert!(message.contains("even in a new session"), "{message}");
    assert_eq!(w.agent.requests().len(), 2);
}
