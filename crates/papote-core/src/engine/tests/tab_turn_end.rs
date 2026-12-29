//! A tab the person shared for one turn (**Allow once**) is shared until that top-level turn
//! ends, however it ends: completed, stopped (driven or waiting on a card), failed, paused at
//! its cap, or its `turn-failed` / `budget-paused` card stopped (after a restart too). A nested
//! run's end is not its caller's: the caller keeps the tab. A tab shared until Papote restarts
//! stays through every end.

use super::call_agent::{call, world_with_helper};
use super::{World, ask_input, both, world};
use crate::card::{BudgetChoice, CardAnswer, TurnFailedChoice};
use crate::conversation::{SettingsPatch, TurnStatus};
use crate::fakes::{Script, block_on};
use crate::plugin::browser::{AccessLevel, ShareDuration, TabAccess, TabId};
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use serde_json::json;

/// Shared for the turn.
const ONCE: TabId = TabId(1);
/// Shared until Papote restarts.
const KEPT: TabId = TabId(2);

fn tabs(w: &World) -> &TabAccess {
    &w.engine.origins.tabs
}

/// Shares [`ONCE`] for the turn and [`KEPT`] until restart with `w`'s conversation.
fn share_both(w: &World, tabs: &TabAccess) {
    tabs.share(
        ONCE,
        &w.conv,
        AccessLevel::Control,
        "docs.rs",
        ShareDuration::Turn,
    )
    .unwrap();
    tabs.share(
        KEPT,
        &w.conv,
        AccessLevel::Read,
        "docs.rs",
        ShareDuration::UntilStopped,
    )
    .unwrap();
}

fn held(w: &World, tabs: &TabAccess) -> Vec<TabId> {
    let mut held: Vec<TabId> = tabs.held_by(&w.conv).into_iter().map(|(t, _)| t).collect();
    held.sort_by_key(|t| t.0);
    held
}

fn stop_failed() -> CardAnswer {
    CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Stop,
        provider: None,
        model: None,
    }
}

fn cap_steps(w: &World, steps: u32) {
    let patch = SettingsPatch {
        max_steps_per_turn: Some(steps),
        max_cost_per_turn: None,
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
}

#[test]
fn a_completed_turn_ends_the_tab_shared_for_it() {
    let w = world();
    share_both(&w, tabs(&w));
    w.provider.push_text("Done.");
    w.send("Read the tab.");
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}

#[test]
fn a_waiting_turn_keeps_it_and_its_stop_ends_it() {
    let w = world();
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    let run = w.send("Choose.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    share_both(&w, tabs(&w));
    assert_eq!(held(&w, tabs(&w)), vec![ONCE, KEPT], "still its turn");
    block_on(w.engine.stop(&w.conv)).unwrap();
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}

#[test]
fn a_stop_of_a_driven_turn_ends_it() {
    let w = world();
    share_both(&w, tabs(&w));
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Half".into(),
        ))]));
    let run = block_on(w.engine.send(&w.conv, "Read the tab.")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run));
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}

#[test]
fn a_failed_turn_ends_it() {
    let w = world();
    share_both(&w, tabs(&w));
    w.provider.push(Script::Refuse(ProviderError::new(
        ProviderErrorKind::Unavailable,
        "down",
    )));
    w.send("Read the tab.");
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}

#[test]
fn a_turn_paused_at_its_cap_ends_it() {
    let w = world();
    cap_steps(&w, 1);
    share_both(&w, tabs(&w));
    w.provider.push_tool_call("toolu_1", "nope__x", json!({}));
    let run = w.send("loop");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}

#[test]
fn a_failed_turn_dismissed_ends_what_was_shared_while_its_card_waited() {
    let w = world();
    w.provider.push(Script::Refuse(ProviderError::new(
        ProviderErrorKind::Unavailable,
        "down",
    )));
    let run = w.send("Read the tab.");
    let card = w.pending_card();
    share_both(&w, tabs(&w));
    assert_eq!(
        block_on(w.engine.answer_card(&card.id, &stop_failed())).unwrap(),
        None
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}

#[test]
fn a_budget_card_stopped_ends_what_was_shared_while_it_waited() {
    let w = world();
    cap_steps(&w, 1);
    w.provider.push_tool_call("toolu_1", "nope__x", json!({}));
    let run = w.send("loop");
    let card = w.pending_card();
    share_both(&w, tabs(&w));
    let stop = CardAnswer::BudgetPaused {
        choice: BudgetChoice::Stop,
    };
    assert_eq!(
        block_on(w.engine.answer_card(&card.id, &stop)).unwrap(),
        None
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}

#[test]
fn an_interrupted_turn_stopped_after_a_restart_ends_it() {
    let w = world();
    w.provider.push_text("never read");
    let run = block_on(w.engine.send(&w.conv, "Read the tab.")).unwrap();
    // The first engine "crashes" before it drives the turn.
    let restarted = w.restarted();
    block_on(restarted.recover()).unwrap();
    let card = w.pending_card();
    share_both(&w, &restarted.origins.tabs);
    assert_eq!(
        block_on(restarted.answer_card(&card.id, &stop_failed())).unwrap(),
        None
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(held(&w, &restarted.origins.tabs), vec![KEPT]);
}

#[test]
fn a_nested_run_ending_leaves_its_caller_the_tab() {
    let w = world_with_helper(false);
    share_both(&w, tabs(&w));
    // A nested run that completes, then one that fails and whose card is stopped.
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Look.", "nested"),
    );
    w.provider.push_text("Looked.");
    w.provider.push_tool_call(
        "t2",
        "papote__call_agent",
        call("helper", "Again.", "nested"),
    );
    w.provider.push(Script::Refuse(ProviderError::new(
        ProviderErrorKind::Unavailable,
        "down",
    )));
    let run = w.send("Read the tab with help.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(
        held(&w, tabs(&w)),
        vec![ONCE, KEPT],
        "a nested run's end and failure are not the caller's"
    );

    let card = w.pending_card();
    assert_ne!(card.turn_id, run, "the nested run's card");
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    let resumed = block_on(w.engine.answer_card(&card.id, &stop_failed()))
        .unwrap()
        .expect("the caller goes on");
    assert_eq!(resumed, run);
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(
        held(&w, tabs(&w)),
        vec![ONCE, KEPT],
        "a nested card stopped ends the nested run alone"
    );

    // The caller's own end takes it back.
    block_on(w.engine.stop(&w.conv)).unwrap();
    assert_eq!(held(&w, tabs(&w)), vec![KEPT]);
}
