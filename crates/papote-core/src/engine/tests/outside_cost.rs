//! An outside agent's own cost ([`SegmentEvent::Cost`], Claude Code's at each result) replaces
//! what Papote estimated the same steps at: in the turn, the conversation and the cost cap.
//!
//! [`SegmentEvent::Cost`]: crate::outside::SegmentEvent::Cost

use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::{ask_input, both};
use crate::card::{CardAnswer, CardBody, QuestionAnswer, TurnCap};
use crate::conversation::TurnStatus;
use crate::fakes::{RecordingSink, block_on};
use crate::ids::{RunId, WorkspaceSlug};
use crate::message::{Block, MessageStatus};
use crate::plugin::activity::{Activity, ActivityInterface};
use crate::provider::ProviderErrorKind;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The main model's tokens of a recorded run on `claude-opus-5-6` (debug-1-b-t5: input,
/// output, 1-hour cache writes, cache reads), for which Claude Code reported $0.5748038.
const RECORDED: [u64; 4] = [8, 4249, 57816, 136_319];
/// That cost in micro-dollars, rounded up; the same tokens at the dearest rates, an unknown
/// model's, come to [`DEAR`] ($2.26).
const REPORTED: u64 = 574_804;
const DEAR: u64 = 2_257_754;
/// A cost cap between the two.
const CAP: u64 = 1_000_000;

/// The saved cost of the turn and of the conversation.
fn costs(w: &Cc, run: &RunId) -> (u64, u64) {
    let turn = block_on(w.engine.turn(run)).unwrap();
    (turn.cost_micros, w.conversation().cost_micros)
}

fn cap_at_one_dollar(w: &Cc) {
    let patch = serde_json::from_value(json!({"maxCostPerTurn": 1})).unwrap();
    block_on(
        w.engine
            .set_settings(&WorkspaceSlug::parse("dev").unwrap(), &patch),
    )
    .unwrap();
}

fn model_entries(sink: &RecordingSink) -> Vec<Activity> {
    let all = sink.activities();
    all.into_iter()
        .filter(|a| a.interface == ActivityInterface::Model)
        .collect()
}

#[test]
fn the_agents_own_cost_replaces_the_estimate_lower_or_higher_once() {
    let w = cc();
    let turn = |estimate, own| {
        vec![
            Do::Start("claude-ran"),
            Do::Step,
            Do::Text("Done."),
            Do::Usage(estimate),
            Do::EndStep,
            Do::Cost(own),
            Do::Finish,
        ]
    };
    // 2,000 tokens at $1 a million: estimated at 2,000, which the agent's 500 replaces.
    w.agent.script(turn(2_000, 500));
    let first = w.send("Hello");
    assert_eq!(costs(&w, &first), (500, 500));
    // And raises: the first turn's correction is not applied again.
    w.agent.script(turn(1_000, 3_000));
    let second = w.send("Again");
    assert_eq!(costs(&w, &second), (3_000, 3_500));
    assert_eq!(costs(&w, &first).0, 500);
}

#[test]
fn each_result_of_a_segment_replaces_the_steps_since_the_one_before() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("One."),
        Do::Usage(2_000),
        Do::EndStep,
        Do::Cost(500),
        Do::Step,
        Do::Text("Two."),
        Do::Usage(1_000),
        Do::EndStep,
        Do::Step,
        Do::Text("Three."),
        Do::Usage(1_000),
        Do::EndStep,
        Do::Cost(700),
        Do::Finish,
    ]);
    let run = w.send("Hello");
    assert_eq!(
        costs(&w, &run),
        (1_200, 1_200),
        "500, then 700 for two steps"
    );
}

#[test]
fn a_step_still_open_at_the_agents_cost_is_not_counted_again_when_it_closes() {
    let sink = Arc::new(RecordingSink::default());
    let w = cc().with_engine(|e| e.with_activity_sink(sink.clone()));
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Whole."),
        Do::Usage(2_000),
        Do::Cost(500),
        Do::Finish,
    ]);
    let run = w.send("Hello");
    assert_eq!(costs(&w, &run), (500, 500), "not 2,500");
    let answer = &w.messages()[1];
    assert_eq!(answer.status, MessageStatus::Complete);
    assert!(matches!(&answer.blocks[..], [Block::Text { text }] if text == "Whole."));
    // Its Activity entry stays the step's: its tokens, at the estimate.
    let entries = model_entries(&sink);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].input_tokens, Some(2_000));
    assert_eq!(entries[0].cost_micros, Some(2_000));
}

#[test]
fn a_failure_after_the_agents_cost_keeps_it_and_cuts_the_open_step() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("One."),
        Do::Usage(1_000),
        Do::EndStep,
        Do::Step,
        Do::Text("Half"),
        Do::Usage(2_000),
        Do::Cost(500),
        Do::Fail(ProviderErrorKind::RateLimit),
    ]);
    let run = w.send("Hello");
    assert!(matches!(w.pending_card().body, CardBody::TurnFailed(_)));
    assert_eq!(costs(&w, &run), (500, 500), "saved with the failure's card");
    let cut = &w.messages()[2];
    assert_eq!(cut.status, MessageStatus::Interrupted);
    assert!(cut.blocks.is_empty());
}

#[test]
fn a_stop_at_the_agents_budget_pauses_on_its_own_cost() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Partial"),
        Do::Usage(2_000),
        Do::EndStep,
        Do::Cost(2_500),
        Do::Budget,
    ]);
    let run = w.send("Spend");
    match w.pending_card().body {
        CardBody::BudgetPaused(data) => {
            assert_eq!(data.cap, Some(TurnCap::Cost));
            assert_eq!(data.spent, 0.0025, "the agent's figure, in dollars");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(costs(&w, &run), (2_500, 2_500));
}

#[test]
fn a_segment_papote_ends_itself_keeps_its_estimate() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__ask", ask_input()),
        Do::Usage(2_000),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    let run = w.send("Pick one");
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 1, "no result came");
    assert_eq!(costs(&w, &run), (2_000, 2_000));
}

#[test]
fn a_side_call_costs_what_the_agent_says() {
    let sink = Arc::new(RecordingSink::default());
    let w = cc().with_engine(|e| e.with_activity_sink(sink.clone()));
    let run = block_on(w.engine.send(&w.conv, "Fix the build of the docs")).unwrap();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Fix the docs build"),
        Do::Usage(1_000),
        Do::EndStep,
        Do::Cost(300),
        Do::Finish,
    ]);
    let title = block_on(w.engine.auto_title(&run)).unwrap();
    assert_eq!(title.as_deref(), Some("Fix the docs build"));
    assert_eq!(w.conversation().cost_micros, 300, "not the 1,000 estimated");
    let entries = model_entries(&sink);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].input_tokens, Some(1_000));
    assert_eq!(entries[0].cost_micros, Some(300));
}

/// A turn whose first step, a call, uses the recorded tokens on `model`, and whose second
/// asks the person: its first segment ends on the question's card, unless the cap is reached
/// at the first step.
fn recorded_then_a_question(model: &'static str) -> Vec<Do> {
    vec![
        Do::Start(model),
        Do::Step,
        Do::Call("t1", "papote__rename", json!({"title": "Renamed"})),
        Do::Tokens(RECORDED),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Step,
        Do::Call("t2", "papote__ask", ask_input()),
        Do::EndStep,
        Do::Ask("t2"),
        Do::Hang,
    ]
}

#[test]
fn at_the_published_price_the_recorded_run_stays_under_a_one_dollar_cap() {
    let w = cc();
    cap_at_one_dollar(&w);
    w.agent.script(recorded_then_a_question("claude-opus-5-6"));
    let run = w.send("Rename it, then ask");
    assert_eq!(
        w.agent.replies().len(),
        1,
        "the first call's result went back"
    );
    let card = w.pending_card();
    assert!(matches!(card.body, CardBody::Question(_)), "not paused");
    assert_eq!(costs(&w, &run).0, REPORTED);

    w.agent
        .script(vec![Do::Step, Do::Text("ok"), Do::EndStep, Do::Finish]);
    let answer = CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["Postgres".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let requests = w.agent.requests();
    assert_eq!(requests[0].budget_micros, Some(CAP));
    assert_eq!(requests[1].budget_micros, Some(CAP - REPORTED));
}

#[test]
fn at_the_dearest_price_the_same_run_is_paused_at_its_first_step() {
    let w = cc();
    cap_at_one_dollar(&w);
    w.agent.script(recorded_then_a_question("claude-mystery-9"));
    let run = w.send("Rename it, then ask");
    assert!(w.agent.replies().is_empty(), "the call's result is held");
    assert!(matches!(w.pending_card().body, CardBody::BudgetPaused(_)));
    assert_eq!(costs(&w, &run).0, DEAR);
}

#[test]
fn the_cost_cap_counts_the_agents_own_cost_not_the_estimate() {
    let w = cc();
    cap_at_one_dollar(&w);
    // The agent takes no message while it runs: one queued meanwhile starts another segment
    // of the same turn, after the cap is checked.
    w.agent.no_inbox.store(true, Ordering::SeqCst);
    w.agent.script(vec![
        Do::Start("claude-mystery-9"),
        Do::Step,
        Do::Text("First part."),
        Do::Tokens(RECORDED),
        Do::Yield,
        Do::EndStep,
        Do::Cost(REPORTED),
        Do::Finish,
    ]);
    w.agent.script(vec![
        Do::Start("claude-mystery-9"),
        Do::Step,
        Do::Text("Second part."),
        Do::EndStep,
        Do::Finish,
    ]);
    let run = block_on(w.engine.send(&w.conv, "Write it")).unwrap();
    let (driven, queued) = both(
        w.engine.drive(&run),
        w.engine.send_with(&w.conv, "In French", &[]),
    );
    driven.unwrap();
    queued.unwrap();
    // Estimated at $2.26, over the cap; the agent's $0.57 is under it: no pause.
    let turn = block_on(w.engine.turn(&run)).unwrap();
    assert_eq!(turn.status, TurnStatus::Completed);
    assert_eq!(costs(&w, &run), (REPORTED, REPORTED));
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2, "one more segment, the same turn");
    assert_eq!(requests[1].budget_micros, Some(CAP - REPORTED));
}
