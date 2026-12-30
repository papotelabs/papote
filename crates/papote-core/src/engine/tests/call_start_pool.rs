//! The budget pool of `papote.call_agent` mode `start` ([`crate::engine::start`]): one cap for
//! the caller's turn and what it started, however the work is spread: its steps, its nested
//! runs, the messages it sends, the calls of one step.

use super::call_agent::call;
use super::call_start::{
    conv_of, costing, pending_of, start_call, started, started_and_done, world,
};
use super::confirm_notify::result_of;
use super::send_message::{idle_target, messages_of, send_card, send_to, text_of};
use crate::card::{BudgetChoice, CardAnswer, CardBody, TurnCap};
use crate::conversation::{ConversationState, SettingsPatch, TurnStatus};
use crate::fakes::{Script, block_on};
use crate::provider::ProviderEvent;
use crate::store::Store;
use serde_json::json;

fn cap_cost(w: &super::World, usd: f64) {
    let cap = SettingsPatch {
        max_steps_per_turn: None,
        max_cost_per_turn: Some(usd),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &cap)).unwrap();
}

#[test]
fn the_pool_is_one_budget_for_the_callers_turn_and_what_it_started() {
    let (w, starter) = world("assistant", "never");
    cap_cost(&w, 0.0003);
    // The caller's own step costs 100 micros of the 300.
    w.provider.push(costing(
        "t1",
        "papote__call_agent",
        call("helper", "Spend.", "start"),
    ));
    w.provider.push_text("Started it.");
    let run = w.send("Start it.");
    let child_turn = starter.turns()[0].clone();
    let t = w.turn(&child_turn);
    assert_eq!(t.pool, Some(run.clone()));
    assert_eq!(t.cost_allowance_micros, 300, "the pool's ceiling");

    // Two steps of 100 each in the started conversation: the pool (100 + 200) is spent.
    for n in 1..=2 {
        w.provider
            .push(costing(&format!("u{n}"), "nope__x", json!({})));
    }
    block_on(w.engine.drive(&child_turn)).unwrap();
    let t = w.turn(&child_turn);
    assert_eq!((t.status, t.cost_micros), (TurnStatus::Waiting, 200));
    let child = started(&w).pop().unwrap();
    assert_eq!(child.state, ConversationState::NeedsYou);
    let card = pending_of(&w, &child.id).pop().expect("budget-paused");
    let CardBody::BudgetPaused(data) = &card.body else {
        panic!("not budget-paused: {card:?}")
    };
    assert_eq!(data.cap, Some(TurnCap::Cost));
    assert_eq!((data.spent, data.limit), (0.0003, 0.0003), "the pool's");
    // The caller's turn counts it: its cap sees 100 + 200.
    let spent = block_on(w.engine.pool_spend_of(&w.turn(&run))).unwrap();
    assert_eq!(spent.cost_micros, 300);

    // Continue once allows one more cap's worth on top of what the pool spent.
    w.provider.push_text("Done.");
    let go = CardAnswer::BudgetPaused {
        choice: BudgetChoice::ContinueOnce,
    };
    block_on(w.engine.answer_card(&card.id, &go)).unwrap();
    block_on(w.engine.drive(&child_turn)).unwrap();
    let t = w.turn(&child_turn);
    assert_eq!(
        (t.status, t.cost_allowance_micros),
        (TurnStatus::Completed, 600)
    );

    // The person's own message there is theirs: the normal per-turn cap, not the pool.
    w.provider.push_text("More done.");
    let theirs = block_on(w.engine.send(&child.id, "And more.")).unwrap();
    block_on(w.engine.drive(&theirs)).unwrap();
    let t = w.turn(&theirs);
    assert_eq!(t.pool, None);
    assert_eq!(
        (t.status, t.cost_allowance_micros),
        (TurnStatus::Completed, 300)
    );
}

#[test]
fn a_start_is_refused_once_the_pool_is_spent() {
    let (w, starter) = world("assistant", "never");
    cap_cost(&w, 0.0001);
    // The step that makes the call spends the whole cap (100 micros): the pool is spent
    // before the conversation could start.
    w.provider.push(costing(
        "t1",
        "papote__call_agent",
        call("helper", "One.", "start"),
    ));
    w.send("Start one.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.contains("budget pool"), "{text}");
    assert!(started(&w).is_empty() && starter.turns().is_empty());
}

#[test]
fn calls_of_one_step_cannot_start_more_than_the_pool_has_steps_for() {
    let (w, starter) = world("assistant", "never");
    let cap = SettingsPatch {
        max_steps_per_turn: Some(3),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &cap)).unwrap();
    // One step, three starts: the step is one of the three, each start charges one more.
    let starts = ["a", "b", "c"].map(|id| ProviderEvent::ToolCall {
        id: id.into(),
        name: "papote__call_agent".into(),
        input: call("helper", "Work.", "start"),
    });
    let mut events: Vec<_> = starts.into_iter().map(Ok).collect();
    events.push(Ok(ProviderEvent::Finished("tool_use".into())));
    w.provider.push(Script::Stream(events));
    w.send("Start three.");

    assert_eq!(started(&w).len(), 2, "the pool had room for two");
    assert_eq!(starter.turns().len(), 2);
    for id in ["a", "b"] {
        let (text, is_error) = result_of(&w, id);
        assert!(!is_error, "{text}");
    }
    let (text, is_error) = result_of(&w, "c");
    assert!(is_error && text.contains("budget pool"), "{text}");
}

#[test]
fn a_nested_run_in_a_pooled_turn_counts_in_the_pool_and_gets_what_is_left_of_it() {
    let (w, starter) = world("boss", "never");
    let cap = SettingsPatch {
        max_steps_per_turn: Some(10),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &cap)).unwrap();
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("helper", "Think.", "nested"),
    );
    w.provider.push_text("Thought.");
    w.provider.push_text("Done.");
    let run = w.send("Start one, then ask the helper something.");

    let nested = block_on(w.store.turns(&w.conv))
        .unwrap()
        .into_iter()
        .find(|t| t.is_nested())
        .expect("a nested run");
    // Steps so far when it started: the first (1), its start (2), the second (3).
    assert_eq!(nested.step_allowance, 7, "what was left of the pool");
    assert_eq!(nested.steps, 1);
    // The caller counts them: 3, the nested step, the last step.
    assert_eq!(w.turn(&run).steps, 5);
    assert_eq!(starter.turns().len(), 1);
}

#[test]
fn a_pool_whose_root_is_deleted_is_what_the_turns_still_on_it_spent_together() {
    let (w, starter) = world("assistant", "never");
    cap_cost(&w, 0.0005);
    for (n, id) in ["t1", "t2"].into_iter().enumerate() {
        w.provider.push(costing(
            id,
            "papote__call_agent",
            call("helper", &format!("Work {n}."), "start"),
        ));
    }
    w.provider.push_text("Started both.");
    w.send("Start two.");
    let turns = starter.turns();
    assert_eq!(turns.len(), 2);
    for (n, turn) in turns.iter().enumerate() {
        w.provider
            .push(costing(&format!("u{n}"), "nope__x", json!({})));
        w.provider.push_text("Worked.");
        block_on(w.engine.drive(turn)).unwrap();
    }
    // The children's ends woke the caller: its turn is over before it is deleted.
    for wake in starter.take_from(2) {
        w.provider.push_text("Noted.");
        block_on(w.engine.drive(&wake)).unwrap();
    }

    block_on(w.engine.delete(&w.conv)).unwrap();
    let spent = block_on(w.engine.pool_spend_of(&w.turn(&turns[0]))).unwrap();
    assert_eq!(
        spent.cost_micros, 200,
        "both children's, not only this turn's"
    );
}

#[test]
fn a_message_an_agent_queued_keeps_the_follow_up_turn_on_the_pool_the_persons_does_not() {
    let (w, starter) = world("boss", "never");
    cap_cost(&w, 0.0003);
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    let run = w.send("Start it.");
    let child = started(&w).pop().unwrap().id;
    let first = starter.turns()[0].clone();

    // The boss writes to the child while its turn is under way: the message is queued there.
    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider.push_text("Asked.");
    w.send("Ask it for more.");
    // Stopped, the child's follow-up turn reads it: still on the pool, not on a fresh cap.
    cap_cost(&w, 0.0009);
    block_on(w.engine.stop(&child)).unwrap();
    let next = block_on(w.engine.continue_with_queued(&child, &first))
        .unwrap()
        .expect("a follow-up turn");
    let t = w.turn(&next);
    assert_eq!(t.pool, Some(run));
    assert_eq!(t.cost_allowance_micros, 300, "the pool's ceiling");

    // What the person queues there is theirs: the normal cap.
    block_on(w.engine.send_with(&child, "Mine too.", &[])).unwrap();
    block_on(w.engine.stop(&child)).unwrap();
    let theirs = block_on(w.engine.continue_with_queued(&child, &next))
        .unwrap()
        .expect("a follow-up turn");
    let t = w.turn(&theirs);
    assert_eq!(t.pool, None);
    assert_eq!(t.cost_allowance_micros, 900, "the normal cap");
}

#[test]
fn a_message_to_a_started_conversation_needs_no_card_and_draws_on_the_senders_pool() {
    // A level that asks at all, so any other conversation keeps the card.
    let (mut w, starter) = world("boss", "important-only");
    let (_, child) = started_and_done(&w, &starter);
    let other = idle_target(&mut w);

    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider.push_text("Asked it.");
    let run = w.send("Ask it to rebuild the index.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no card");
    let (text, is_error) = result_of(&w, "s1");
    assert!(
        !is_error && text.starts_with("Sent to the conversation"),
        "{text}"
    );
    let turns = starter.turns();
    assert_eq!(turns.len(), 2, "it started a turn in the idle conversation");
    assert_eq!(w.turn(&turns[1]).pool, Some(run), "on the sender's pool");
    let got = messages_of(&w, &child);
    assert!(
        text_of(got.last().unwrap()).contains("Please rebuild the index."),
        "{got:?}"
    );
    assert_eq!(conv_of(&w, &child).state, ConversationState::Working);

    // Any other conversation keeps the card.
    w.provider
        .push_tool_call("s2", "papote__send_message", send_to(&other));
    w.provider.push_text("Asked.");
    let run = w.send("Ask the other one too.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let (_, action, _) = send_card(&w);
    assert!(action.starts_with("Send a message to"), "{action}");
}

#[test]
fn on_never_ask_a_message_to_a_started_conversation_still_draws_on_the_senders_pool() {
    let (w, starter) = world("boss", "never");
    let (_, child) = started_and_done(&w, &starter);

    w.provider
        .push_tool_call("s1", "papote__send_message", send_to(&child));
    w.provider.push_text("Asked it.");
    let run = w.send("Ask it to rebuild the index.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "no card");
    let turns = starter.turns();
    assert_eq!(turns.len(), 2, "it started a turn in the idle conversation");
    assert_eq!(w.turn(&turns[1]).pool, Some(run), "on the sender's pool");
}
