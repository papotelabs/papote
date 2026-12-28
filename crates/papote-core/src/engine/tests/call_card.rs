//! The `agent-call` card of a nested `papote.call_agent` run: raised with the run, its outcome
//! set when the run completes, is stopped, or is cut off by a restart.

use super::World;
use super::agents::{file, start_with, with_agents};
use super::ask_input;
use crate::call_agent::{AgentCallData, AgentCallEnd, AgentCallOutcome};
use crate::card::{BudgetChoice, Card, CardAnswer, CardBody, CardOutcome};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::{SettingsPatch, Turn, TurnStatus};
use crate::fakes::block_on;
use crate::store::{ChangeSet, Store};
use serde_json::{Value, json};

fn call(agent: &str, task: &str, mode: &str) -> Value {
    json!({ "agent": agent, "task": task, "mode": mode })
}

/// A conversation of the Assistant, with `helper` and `reviewer` beside it; set to never ask
/// unless `asks`.
fn world(asks: bool) -> World {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().push(file(
        ".papote/agents/helper.md",
        "---\nname: helper\ndescription: Helps.\n---\nHelp the agent that calls you.",
    ));
    start_with(&mut w, "assistant");
    if !asks {
        let patch = ChoicePatch {
            approval_mode: Some(ApprovalMode::Never),
            ..Default::default()
        };
        block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    }
    w
}

fn agent_calls(w: &World) -> Vec<Card> {
    w.cards()
        .into_iter()
        .filter(|c| matches!(c.body, CardBody::AgentCall(_)))
        .collect()
}

fn nested_turn(w: &World) -> Turn {
    block_on(w.store.turns(&w.conv))
        .unwrap()
        .into_iter()
        .find(Turn::is_nested)
        .expect("a nested run")
}

fn ended(card: &Card) -> Option<AgentCallEnd> {
    match &card.outcome {
        Some(CardOutcome::AgentCall(AgentCallOutcome { outcome })) => Some(*outcome),
        other => {
            assert!(other.is_none(), "not an agent-call outcome: {other:?}");
            None
        }
    }
}

#[test]
fn a_nested_call_raises_a_card_that_ends_completed() {
    let w = world(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.\nIn full.", "nested"),
    );
    w.provider.push_text("Looks fine.");
    w.provider.push_text("Reviewed.");
    let run = w.send("Get main.rs reviewed.");

    let cards = agent_calls(&w);
    assert_eq!(cards.len(), 1, "{cards:?}");
    let card = &cards[0];
    assert_eq!(card.kind(), "agent-call");
    assert_eq!(card.turn_id, run, "the caller's turn owns it");
    assert_eq!(card.tool_call_id.as_ref().map(|t| t.0.as_str()), Some("t1"));
    assert_eq!(card.status, None, "it waits for nobody");
    // The person reads it (Copy text, an export): the agent by its label.
    assert_eq!(card.fallback, "Called Reviewer: Review main.rs.");
    let CardBody::AgentCall(data) = &card.body else {
        unreachable!("filtered")
    };
    assert_eq!(
        data,
        &AgentCallData {
            agent: "reviewer".into(),
            task: "Review main.rs.\nIn full.".into(),
            run: nested_turn(&w).id,
        }
    );
    assert_eq!(ended(card), Some(AgentCallEnd::Completed));
    assert!(card.settled_at.is_some());
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn the_card_survives_the_gate_and_a_card_inside_the_run() {
    let w = world(true);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Pick a database.", "nested"),
    );
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    w.provider.push_text("SQLite it is.");
    w.provider.push_text("Done.");
    let run = w.send("Choose a database.");

    // The gate's card first: the run, and its card, wait for the answer.
    assert!(agent_calls(&w).is_empty());
    let gate = w.pending_card();
    let confirm = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let resumed = block_on(w.engine.answer_card(&gate.id, &confirm))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();

    // Held on the nested run's own question: the call card is there, with no outcome yet.
    let cards = agent_calls(&w);
    assert_eq!(cards.len(), 1);
    assert_eq!(ended(&cards[0]), None);
    let question = w.pending_card();
    assert_ne!(question.turn_id, run);

    let answer = CardAnswer::Question {
        answers: vec![crate::card::QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    let again = block_on(w.engine.answer_card(&question.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&again)).unwrap();

    let cards = agent_calls(&w);
    assert_eq!(cards.len(), 1, "one card for the one call: {cards:?}");
    assert_eq!(ended(&cards[0]), Some(AgentCallEnd::Completed));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn stop_ends_the_card_stopped() {
    let w = world(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Pick a database.", "nested"),
    );
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    w.send("Choose a database.");
    assert_eq!(ended(&agent_calls(&w)[0]), None);

    block_on(w.engine.stop(&w.conv)).unwrap();

    let cards = agent_calls(&w);
    assert_eq!(cards.len(), 1);
    assert_eq!(ended(&cards[0]), Some(AgentCallEnd::Stopped));
    assert_eq!(cards[0].status, None, "never pending, so never expired");
}

#[test]
fn stop_on_a_card_inside_the_run_ends_the_call_card_stopped() {
    let w = world(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Pick a database.", "nested"),
    );
    w.provider.push_tool_call("n1", "nope__x", json!({}));
    w.provider.push_tool_call("n2", "nope__x", json!({}));
    w.provider.push_text("Without the helper, then.");
    // The nested run's cap is two steps: it pauses on its own `budget-paused` card.
    let patch = SettingsPatch {
        max_steps_per_turn: Some(2),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    let run = w.send("Choose a database.");
    let paused = w.pending_card();
    assert!(matches!(paused.body, CardBody::BudgetPaused(_)));
    assert_eq!(paused.turn_id, nested_turn(&w).id, "the nested run's card");
    assert_eq!(ended(&agent_calls(&w)[0]), None);

    let stop = CardAnswer::BudgetPaused {
        choice: BudgetChoice::Stop,
    };
    let top = block_on(w.engine.answer_card(&paused.id, &stop))
        .unwrap()
        .expect("the caller goes on");
    assert_eq!(top, run);
    block_on(w.engine.drive(&top)).unwrap();

    let cards = agent_calls(&w);
    assert_eq!(cards.len(), 1);
    assert_eq!(ended(&cards[0]), Some(AgentCallEnd::Stopped));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_restart_cuts_the_run_off_and_the_card_says_interrupted() {
    let w = world(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Pick a database.", "nested"),
    );
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    w.send("Choose a database.");
    // As a crash leaves it: the nested run still marked running.
    let mut nested = nested_turn(&w);
    nested.status = TurnStatus::Running;
    block_on(w.store.commit(ChangeSet {
        turns: vec![nested.clone()],
        ..Default::default()
    }))
    .unwrap();

    let engine = w.restarted();
    block_on(engine.recover()).unwrap();

    assert_eq!(w.turn(&nested.id).status, TurnStatus::Stopped);
    let cards = agent_calls(&w);
    assert_eq!(cards.len(), 1);
    assert_eq!(ended(&cards[0]), Some(AgentCallEnd::Interrupted));
}

#[test]
fn handoff_and_new_raise_no_agent_call_card() {
    let w = world(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "new"),
    );
    w.provider.push_tool_call(
        "t2",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "handoff"),
    );
    w.provider.push_text("Reviewing.");
    w.send("Get main.rs reviewed.");
    assert!(agent_calls(&w).is_empty());
}
