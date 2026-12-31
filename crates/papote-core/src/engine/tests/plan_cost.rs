//! A turn on a subscription plan counts its cost as the rise of the plan's five-hour window,
//! and the per-turn cost cap (`maxCostPerTurn`) is then in percent of that window, not dollars.

use super::outside::{Cc, cc};
use super::outside_fake::Do;
use crate::card::{CapUnit, CardBody, TurnCap};
use crate::conversation::Turn;
use crate::fakes::block_on;
use crate::ids::{RunId, WorkspaceSlug};
use crate::outside::PlanWindow;
use serde_json::json;

/// When the window resets, in Unix seconds, and the next one's.
const RESET: u64 = 1_800_000_000;
const NEXT_RESET: u64 = RESET + 18_000;
/// The tokens of a recorded run, which cost $2.26 on a model the table does not know.
const RECORDED: [u64; 4] = [8, 4249, 57_816, 136_319];

fn cap_at(w: &Cc, value: f64) {
    let patch = serde_json::from_value(json!({ "maxCostPerTurn": value })).unwrap();
    block_on(
        w.engine
            .set_settings(&WorkspaceSlug::parse("dev").unwrap(), &patch),
    )
    .unwrap();
}

fn turn_of(w: &Cc, run: &RunId) -> Turn {
    block_on(w.engine.turn(run)).unwrap()
}

/// A turn that ends at once with `readings` of the five-hour window.
fn readings(readings: &[(f64, u64)]) -> Vec<Do> {
    let mut script = vec![Do::Start("claude-ran"), Do::Step, Do::Text("Done.")];
    script.extend(readings.iter().map(|&(u, at)| Do::FiveHour(u, at)));
    script.extend([Do::Usage(2_000), Do::EndStep, Do::Finish]);
    script
}

#[test]
fn a_turns_cost_is_the_rise_of_the_five_hour_window_apart_from_its_dollars() {
    let w = cc();
    w.agent.script(readings(&[(0.42, RESET), (0.47, RESET)]));
    let run = w.send("Hello");
    let turn = turn_of(&w, &run);
    assert_eq!(turn.plan_micros, Some(5_000_000), "5 %");
    assert_eq!(turn.cost_micros, 2_000, "the dollar estimate stays, apart");
    let session = w.conversation().outside_session.unwrap();
    assert_eq!(session.plan_micros, 5_000_000);
    assert_eq!(
        session.plan_cost_micros, 2_000,
        "the plan covers those dollars"
    );

    // The next turn starts from the 47 % the session holds, so its first report counts.
    w.agent.script(readings(&[(0.50, RESET)]));
    let run = w.send("Again");
    let turn = turn_of(&w, &run);
    assert_eq!(turn.plan_micros, Some(3_000_000), "47 % to 50 %");
    let session = w.conversation().outside_session.unwrap();
    assert_eq!(
        (session.plan_micros, session.plan_cost_micros),
        (8_000_000, 4_000)
    );
}

#[test]
fn a_window_that_reset_during_the_turn_counts_the_new_windows_use_alone() {
    let w = cc();
    w.agent
        .script(readings(&[(0.90, RESET), (0.05, NEXT_RESET)]));
    let run = w.send("Hello");
    assert_eq!(turn_of(&w, &run).plan_micros, Some(5_000_000));

    // The utilization fell with the same reset time: a reset all the same.
    w.agent.script(readings(&[(0.02, NEXT_RESET)]));
    let run = w.send("Again");
    assert_eq!(
        turn_of(&w, &run).plan_micros,
        Some(2_000_000),
        "5 % to 2 %: a new window, whose 2 % count"
    );
}

#[test]
fn a_provider_that_reports_no_window_keeps_its_dollars() {
    let w = cc();
    w.agent.script(readings(&[]));
    let run = w.send("Hello");
    let turn = turn_of(&w, &run);
    assert_eq!((turn.plan_micros, turn.cost_micros), (None, 2_000));
    let session = w.conversation().outside_session.unwrap();
    assert_eq!((session.plan_micros, session.plan_cost_micros), (0, 0));
}

#[test]
fn the_cap_is_a_percent_of_the_window_on_a_plan_and_the_agent_gets_no_dollar_backstop() {
    let w = cc();
    w.agent.script(readings(&[(0.47, RESET)]));
    w.send("Hello");
    cap_at(&w, 3.0);
    // 47 % to 52 % is over 3 %, at the step that asks for a tool.
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__rename", json!({"title": "Renamed"})),
        Do::FiveHour(0.52, RESET),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    let run = w.send("Spend");
    assert_eq!(
        w.agent.requests()[1].budget_micros,
        None,
        "no dollar backstop"
    );
    assert!(w.agent.replies().is_empty(), "the call's result is held");
    match w.pending_card().body {
        CardBody::BudgetPaused(data) => {
            assert_eq!(data.cap, Some(TurnCap::Cost));
            assert_eq!(data.unit, Some(CapUnit::PlanPercent));
            assert_eq!((data.spent, data.limit), (5.0, 3.0), "percent");
            assert_eq!((data.currency, data.measured), (None, Some(true)));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(turn_of(&w, &run).plan_micros, Some(5_000_000));
}

#[test]
fn dollars_never_trip_a_percent_cap() {
    let w = cc();
    cap_at(&w, 1.0);
    // $2.26 estimated on a model the table does not know, but 0.5 % of the window.
    w.agent.script(vec![
        Do::Start("claude-mystery-9"),
        Do::FiveHour(0.400, RESET),
        Do::Step,
        Do::Call("t1", "papote__rename", json!({"title": "Renamed"})),
        Do::Tokens(RECORDED),
        Do::FiveHour(0.405, RESET),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Step,
        Do::Call("t2", "papote__ask", super::ask_input()),
        Do::EndStep,
        Do::Ask("t2"),
        Do::Hang,
    ]);
    let run = w.send("Rename it, then ask");
    assert!(
        matches!(w.pending_card().body, CardBody::Question(_)),
        "not paused"
    );
    let turn = turn_of(&w, &run);
    assert_eq!(turn.plan_micros, Some(500_000));
    assert!(turn.cost_micros > 1_000_000, "{}", turn.cost_micros);
}

#[test]
fn a_cost_cap_of_zero_is_no_cap_on_a_plan_too() {
    let w = cc();
    w.agent.script(readings(&[(0.1, RESET)]));
    w.send("Hello");
    cap_at(&w, 0.0);
    w.agent.script(readings(&[(0.9, RESET)]));
    let run = w.send("Again");
    assert_eq!(turn_of(&w, &run).plan_micros, Some(80_000_000));
    assert_eq!(turn_of(&w, &run).cost_allowance_micros, 0);
}

#[test]
fn the_rise_is_never_negative_and_a_missing_reset_time_is_no_reset() {
    let window = |utilization, resets_at| PlanWindow {
        utilization,
        resets_at,
    };
    assert_eq!(
        window(0.42, None).rise_micros(&window(0.47, None)),
        5_000_000
    );
    assert_eq!(window(0.42, None).rise_micros(&window(0.42, Some(1))), 0);
    assert_eq!(window(0.9, Some(1)).rise_micros(&window(0.9, Some(1))), 0);
    assert_eq!(
        window(0.9, Some(1)).rise_micros(&window(f64::NAN, Some(1))),
        0
    );
}
