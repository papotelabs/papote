//! `papote.get_settings` and `papote.set_settings`: a change waits on the gate's card and is
//! applied once confirmed; a decline changes nothing; a conversation set to never ask applies
//! it at once.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::{TurnStatus, WorkspaceSettings};
use crate::fakes::block_on;
use serde_json::json;

fn settings(w: &World) -> WorkspaceSettings {
    block_on(w.engine.workspace_snapshot(&w.slug))
        .unwrap()
        .workspace
        .settings
}

fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

/// A conversation set to never ask, so `papote.set_settings` applies at once.
fn never_ask(w: &World) {
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

#[test]
fn a_change_waits_for_the_card_and_applies_once_confirmed() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__set_settings",
        json!({ "maxCostPerTurn": 20 }),
    );
    w.provider.push_text("Raised.");
    let run = w.send("Set the cost cap to $20.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(
        settings(&w).max_cost_per_turn,
        0.0,
        "nothing before the answer"
    );
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::ChangesWorkspace);
    assert_eq!(data.tool.as_deref(), Some("papote.set_settings"));
    assert!(
        data.details
            .contains("| maxCostPerTurn | 0 (no cap) | $20 or 20 % of the plan |"),
        "{}",
        data.details
    );

    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(settings(&w).max_cost_per_turn, 20.0);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Settings changed: maxCostPerTurn 0 (no cap) → $20 or 20 % of the plan. \
             The per-turn caps apply from the next turn."
                .into(),
            false
        )
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_decline_changes_nothing() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__set_settings",
        json!({ "maxStepsPerTurn": 1000 }),
    );
    w.provider.push_text("Left it.");
    w.send("Set a step cap.");
    answer(&w, ConfirmChoice::Decline, Some("Too many."));
    assert_eq!(settings(&w).max_steps_per_turn, 0);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to run papote.set_settings. Reason: Too many.".into(),
            true
        )
    );
}

#[test]
fn never_ask_applies_at_once_and_a_bad_value_shows_no_card() {
    let w = world();
    never_ask(&w);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__set_settings",
        json!({ "maxStepsPerTurn": -1 }),
    );
    w.provider.push_tool_call(
        "toolu_2",
        "papote__set_settings",
        json!({ "maxStepsPerTurn": 300 }),
    );
    w.provider
        .push_tool_call("toolu_3", "papote__get_settings", json!({}));
    w.provider.push_text("Done.");
    let run = w.send("Set the step cap.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(result_of(&w, "toolu_1").1, "-1 steps is refused");
    assert_eq!(
        result_of(&w, "toolu_2").0,
        "Settings changed: maxStepsPerTurn 0 (no cap) → 300. The per-turn caps apply from the \
         next turn. (Not asked: your approval level lets this through.)"
    );
    assert_eq!(settings(&w).max_steps_per_turn, 300);
    let (read, is_error) = result_of(&w, "toolu_3");
    assert!(!is_error);
    assert!(read.contains("\"maxStepsPerTurn\": 300"), "{read}");
    assert!(read.ends_with("\n\nmaxCostPerTurn 0: no cap."), "{read}");
}

#[test]
fn zero_is_accepted_as_no_cap() {
    let w = world();
    let capped = crate::conversation::SettingsPatch {
        max_steps_per_turn: Some(100),
        max_cost_per_turn: Some(5.0),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &capped)).unwrap();
    never_ask(&w);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__set_settings",
        json!({ "maxStepsPerTurn": 0, "maxCostPerTurn": 0 }),
    );
    w.provider
        .push_tool_call("toolu_2", "papote__get_settings", json!({}));
    w.provider.push_text("Done.");
    w.send("Lift the caps.");

    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Settings changed: maxStepsPerTurn 100 → 0 (no cap), maxCostPerTurn $5 or 5 % of the plan → 0 (no cap). \
             The per-turn caps apply from the next turn. (Not asked: your approval level lets \
             this through.)"
                .into(),
            false
        )
    );
    assert_eq!(settings(&w).max_steps_per_turn, 0);
    assert_eq!(settings(&w).max_cost_per_turn, 0.0);
    let (read, _) = result_of(&w, "toolu_2");
    assert!(
        read.ends_with("\n\nmaxStepsPerTurn and maxCostPerTurn 0: no cap."),
        "{read}"
    );
}
