//! `papote.set_conversation_level`, and the approval level of `papote.set_agent_defaults`: one
//! card per call, saying before → after and what still asks; a decline changes nothing; a
//! confirmed change is saved on the conversation and applies from its next turn, the running
//! turn keeping its level; an unknown level is refused without a card; a level that lets the
//! change through applies it at once unless the new level lets more through.

use super::confirm_notify::result_of;
use super::request_tool::{custom, world_of};
use super::{World, world};
use crate::agent_default::AgentDefault;
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmWhy, ConfirmationData};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::State;
use serde_json::{Value, json};

const SET_LEVEL: &str = "papote__set_conversation_level";
const SET_DEFAULTS: &str = "papote__set_agent_defaults";
const GET_DEFAULTS: &str = "papote__get_agent_defaults";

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

fn pending_data(w: &World) -> ConfirmationData {
    let card = w.pending_card();
    let CardBody::Confirmation(data) = card.body else {
        panic!("not a confirmation: {card:?}")
    };
    data
}

fn choose(w: &World, mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

fn json_of(w: &World, id: &str) -> Value {
    let (text, is_error) = result_of(w, id);
    assert!(!is_error, "{id}: {text}");
    serde_json::from_str(&text).unwrap()
}

#[test]
fn one_card_then_the_next_turn_runs_on_the_new_level_and_this_one_keeps_its_own() {
    let w = world();
    w.provider
        .push_tool_call("t1", SET_LEVEL, json!({ "level": "never" }));
    // Later in the same turn: a change of setting, which Only most important asks about.
    w.provider.push_tool_call(
        "t2",
        "papote__set_settings",
        json!({ "maxCostPerTurn": 20 }),
    );
    w.provider.push_text("Done.");
    let run = w.send("Stop asking me for permissions.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.cards().len(), 1, "one card");
    let data = pending_data(&w);
    assert_eq!(data.tool.as_deref(), Some("papote.set_conversation_level"));
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert_eq!(
        data.action,
        "Change this conversation's approval level to Never ask"
    );
    for said in [
        "**Only most important** → **Never ask**",
        "**Stops asking: runs without a card**",
        "- changing a setting\n",
        "**Still asks, at every level**",
        "- giving a plugin a large permission\n",
        "- deleting a workspace\n",
        "This turn keeps Only most important",
    ] {
        assert!(data.details.contains(said), "{said}: {}", data.details);
    }
    assert_eq!(
        w.conversation().approval_mode,
        ApprovalMode::ImportantOnly,
        "nothing before the answer"
    );

    answer(&w, ConfirmChoice::Confirm, None);
    let applied = json_of(&w, "t1");
    assert_eq!(applied["before"]["id"], "important-only");
    assert_eq!(
        applied["after"],
        json!({ "id": "never", "name": "Never ask" })
    );
    assert_eq!(applied["effectiveFrom"], "next turn");
    assert_eq!(applied["asked"], true);
    assert!(
        applied["stillAsks"]
            .as_array()
            .unwrap()
            .contains(&json!("deleting a workspace"))
    );
    assert_eq!(w.conversation().approval_mode, ApprovalMode::Never, "saved");
    // The running turn keeps Only most important: the change of setting still asks.
    assert_eq!(w.cards().len(), 2);
    assert_eq!(
        pending_data(&w).tool.as_deref(),
        Some("papote.set_settings")
    );
    answer(&w, ConfirmChoice::Decline, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().approval_mode, ApprovalMode::Never);

    // The next turn runs on Never ask: the same change goes through without a card.
    w.provider.push_tool_call(
        "t3",
        "papote__set_settings",
        json!({ "maxCostPerTurn": 30 }),
    );
    w.provider.push_text("Raised.");
    let next = w.send("Raise the cost cap to $30.");
    assert_eq!(w.turn(&next).status, TurnStatus::Completed);
    assert_eq!(w.cards().len(), 2, "no card");
    assert!(!result_of(&w, "t3").1);
}

#[test]
fn a_decline_changes_nothing() {
    let w = world();
    w.provider
        .push_tool_call("t1", SET_LEVEL, json!({ "level": "never" }));
    w.provider.push_text("Left it.");
    w.send("Never ask me.");
    answer(&w, ConfirmChoice::Decline, Some("Not now."));
    assert_eq!(w.conversation().approval_mode, ApprovalMode::ImportantOnly);
    assert_eq!(
        result_of(&w, "t1"),
        (
            "The person declined to run papote.set_conversation_level. Reason: Not now.".into(),
            true
        )
    );
}

#[test]
fn an_unknown_level_is_refused_with_the_valid_ones_and_the_same_level_changes_nothing() {
    let w = world();
    w.provider
        .push_tool_call("t1", SET_LEVEL, json!({ "level": "lax" }));
    w.provider
        .push_tool_call("t2", SET_LEVEL, json!({ "level": "important-only" }));
    w.provider
        .push_tool_call("t3", SET_LEVEL, json!({ "level": "Never ask" }));
    w.provider.push_text("Cannot.");
    let run = w.send("Put this on lax.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(
        result_of(&w, "t1"),
        (
            "unknown approval level \"lax\"; the levels: ask-every (Ask every), ask-large (Ask \
             for shells), important-only (Only most important), never (Never ask)"
                .into(),
            true
        )
    );
    assert_eq!(
        result_of(&w, "t2"),
        (
            "Nothing to change: this conversation is already on Only most important \
             (important-only)."
                .into(),
            false
        )
    );
    assert!(result_of(&w, "t3").0.starts_with("invalid params: "));
    assert_eq!(w.conversation().approval_mode, ApprovalMode::ImportantOnly);
}

#[test]
fn a_level_that_lets_it_through_applies_a_stricter_one_at_once_and_asks_for_a_looser_one() {
    let w = world();
    choose(&w, ApprovalMode::Never);
    w.provider
        .push_tool_call("t1", SET_LEVEL, json!({ "level": "ask-every" }));
    w.provider.push_text("Stricter.");
    let run = w.send("Ask me before everything from now on.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(json_of(&w, "t1")["asked"], false);
    assert_eq!(w.conversation().approval_mode, ApprovalMode::AskEvery);

    // A level of the person's own that allows changing levels but asks before a program:
    // a move to Never ask lets more through, so it still asks.
    let level = custom(&[("program:*", State::Ask)]);
    let (w, _) = world_of("helper", "custom", &[level]);
    w.provider
        .push_tool_call("t1", SET_LEVEL, json!({ "level": "never" }));
    w.provider.push_text("Waiting.");
    let run = w.send("Stop asking.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(
        pending_data(&w)
            .details
            .contains("- other programs (cargo, git…)\n")
    );
}

#[test]
fn a_level_that_denies_changing_levels_refuses_without_a_card() {
    let deny = custom(&[("settings.change:approvalLevels", State::Deny)]);
    let (w, _) = world_of("helper", "custom", &[deny]);
    w.provider
        .push_tool_call("t1", SET_LEVEL, json!({ "level": "ask-every" }));
    w.provider.push_tool_call(
        "t2",
        SET_DEFAULTS,
        json!({ "agent": "assistant", "approvalLevel": "ask-every" }),
    );
    w.provider.push_text("Cannot.");
    let run = w.send("Ask me before everything.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    for id in ["t1", "t2"] {
        assert_eq!(
            result_of(&w, id),
            (
                "refused by the agent's approval level: it may not change approval levels here"
                    .into(),
                true
            ),
            "{id}"
        );
    }
}

fn general_level(w: &World) -> Option<ApprovalMode> {
    block_on(w.engine.general_agent_default(&w.slug))
        .unwrap()
        .default
        .approval_mode
}

fn assistant_default(w: &World) -> Option<AgentDefault> {
    block_on(w.engine.agent_defaults(&w.slug))
        .unwrap()
        .into_iter()
        .find(|r| r.name == "assistant")
        .and_then(|r| r.default)
}

#[test]
fn set_agent_defaults_sets_an_agents_and_the_general_level_and_get_shows_them() {
    let w = world();
    choose(&w, ApprovalMode::Never);
    // Stricter than what agents inherit now (Only most important): applied at once.
    w.provider.push_tool_call(
        "t1",
        SET_DEFAULTS,
        json!({ "agent": "*", "approvalLevel": "ask-every" }),
    );
    w.provider.push_tool_call("t2", GET_DEFAULTS, json!({}));
    // Looser than the Ask every it inherits now: one card, even on Never ask.
    w.provider.push_tool_call(
        "t3",
        SET_DEFAULTS,
        json!({ "agent": "assistant", "approvalLevel": "ask-large" }),
    );
    // Back to inherited (Ask every): stricter, at once.
    w.provider.push_tool_call(
        "t4",
        SET_DEFAULTS,
        json!({ "agent": "assistant", "approvalLevel": null }),
    );
    w.provider.push_tool_call("t5", GET_DEFAULTS, json!({}));
    w.provider.push_text("Done.");
    let run = w.send("Ask before everything in new conversations, but less for the Assistant.");

    let (t1, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{t1}");
    assert!(
        t1.starts_with(
            "Defaults of the workspace's general default changed: approval level inherited \
             (Only most important) → Ask every."
        ),
        "{t1}"
    );
    assert!(t1.ends_with("(Not asked: your approval level lets this through.)"));
    assert_eq!(general_level(&w), Some(ApprovalMode::AskEvery));
    let read = json_of(&w, "t2");
    assert_eq!(
        read["general"]["approvalLevel"],
        json!({ "value": "ask-every", "name": "Ask every", "from": "own" })
    );
    assert_eq!(
        read["agents"][0]["approvalLevel"],
        json!({ "value": "ask-every", "name": "Ask every", "from": "inherited" })
    );

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.cards().len(), 1, "one card");
    let data = pending_data(&w);
    assert_eq!(data.tool.as_deref(), Some("papote.set_agent_defaults"));
    assert!(
        data.details
            .contains("| approval level | inherited (Ask every) | Ask for shells |\n"),
        "{}",
        data.details
    );
    assert!(data.details.contains("**Still asks, at every level**"));
    answer(&w, ConfirmChoice::Confirm, None);
    assert!(!result_of(&w, "t3").1, "{}", result_of(&w, "t3").0);

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.cards().len(), 1, "null back to a stricter level: no card");
    assert!(!result_of(&w, "t4").1, "{}", result_of(&w, "t4").0);
    assert_eq!(assistant_default(&w), None, "nothing left of it");
    let read = json_of(&w, "t5");
    assert_eq!(read["agents"][0]["approvalLevel"]["from"], "inherited");

    // A new conversation starts on the general default's level; this one keeps its own.
    let new = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    assert_eq!(new.approval_mode, ApprovalMode::AskEvery);
    assert_eq!(w.conversation().approval_mode, ApprovalMode::Never);
}

#[test]
fn an_agents_own_level_is_saved_once_confirmed_and_a_decline_keeps_it() {
    let w = world();
    w.provider.push_tool_call(
        "t1",
        SET_DEFAULTS,
        json!({ "agent": "assistant", "approvalLevel": "never" }),
    );
    w.provider.push_text("Set.");
    w.send("New Assistant conversations should never ask.");
    assert!(
        pending_data(&w)
            .details
            .contains("| approval level | inherited (Only most important) | Never ask |")
    );
    answer(&w, ConfirmChoice::Decline, Some("No."));
    assert_eq!(assistant_default(&w), None);

    w.provider.push_tool_call(
        "t2",
        SET_DEFAULTS,
        json!({ "agent": "assistant", "approvalLevel": "never" }),
    );
    w.provider.push_text("Set.");
    w.send("Yes, really.");
    answer(&w, ConfirmChoice::Confirm, None);
    let expected: AgentDefault =
        serde_json::from_value(json!({ "approvalMode": "never" })).unwrap();
    assert_eq!(assistant_default(&w), Some(expected));
    assert!(result_of(&w, "t2").0.contains("Still asks: "));
    let new = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    assert_eq!(new.approval_mode, ApprovalMode::Never);
}
