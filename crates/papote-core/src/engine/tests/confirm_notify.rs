//! `papote.confirm` (its card waits; the answer is the result) and `papote.notify` (a card that
//! waits for nobody, its button, its rate limit).

use super::{World, world};
use crate::card::{CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::confirm::{ConfirmChoice, ConfirmDecision};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::message::{Block, Role};
use crate::notify::{NotificationOutcome, NotifyAction, RATE_LIMITED};
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::parse;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::{Value, json};

/// The result the model got for the call `id`.
pub(super) fn result_of(w: &World, id: &str) -> (String, bool) {
    w.messages()
        .iter()
        .filter(|m| m.role == Role::Tool)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } if tool_call_id.0 == id => Some((content.clone(), *is_error)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no result for {id}"))
}

/// The `failure` of the result of call `id`.
pub(super) fn failure_of(w: &World, id: &str) -> Option<crate::message::ToolFailure> {
    w.messages()
        .iter()
        .filter(|m| m.role == Role::Tool)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                failure,
                ..
            } if tool_call_id.0 == id => Some(*failure),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no result for {id}"))
}

fn confirm_input() -> Value {
    json!({ "action": "Delete the release v1.2", "details": "On GitHub: `v1.2`",
        "why": "hard-to-undo" })
}

fn answer(choice: ConfirmChoice, reason: Option<&str>) -> CardAnswer {
    CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    }
}

#[test]
fn confirm_waits_and_confirm_resumes_with_confirmed() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__confirm", confirm_input());
    w.provider.push_text("Deleted.");
    let run = w.send("Delete v1.2.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    let card = w.pending_card();
    assert_eq!(card.kind(), "confirmation");
    assert_eq!(
        card.fallback,
        "Confirmation: Delete the release v1.2 (hard-to-undo)"
    );
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(wire["data"]["source"], "agent");

    let resumed = block_on(
        w.engine
            .answer_card(&card.id, &answer(ConfirmChoice::Confirm, None)),
    )
    .unwrap();
    assert_eq!(resumed.as_ref(), Some(&run));
    block_on(w.engine.drive(&run)).unwrap();

    assert_eq!(result_of(&w, "toolu_1"), ("Confirmed.".into(), false));
    let card = w.cards().into_iter().next().unwrap();
    assert_eq!(card.status, Some(CardStatus::Answered));
    assert!(card.settled_at.is_some());
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_decline_is_a_normal_result_with_the_reason() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__confirm", confirm_input());
    w.provider.push_text("I will not delete it.");
    let run = w.send("Delete v1.2.");
    let card = w.pending_card();

    let long = "x".repeat(1001);
    let too_long = block_on(
        w.engine
            .answer_card(&card.id, &answer(ConfirmChoice::Decline, Some(&long))),
    );
    assert!(matches!(too_long, Err(EngineError::Invalid(_))));
    let wrong = block_on(w.engine.answer_card(&card.id, &CardAnswer::Notification {}));
    assert!(matches!(wrong, Err(EngineError::Invalid(_))));

    block_on(w.engine.answer_card(
        &card.id,
        &answer(ConfirmChoice::Decline, Some("Users still download it")),
    ))
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Declined by the person: Users still download it.".into(),
            false
        )
    );
    let card = w.cards().into_iter().next().unwrap();
    assert_eq!(card.status, Some(CardStatus::Declined));
    match card.outcome {
        Some(CardOutcome::Confirmation(o)) => {
            assert_eq!(o.decision, ConfirmDecision::Declined);
        }
        other => panic!("{other:?}"),
    }
    // The record reads back from the store as it was written.
    let back: crate::card::Card =
        serde_json::from_value(serde_json::to_value(&w.cards()[0]).unwrap()).unwrap();
    assert_eq!(back, w.cards()[0]);
}

#[test]
fn a_bad_confirm_call_shows_no_card() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__confirm",
        json!({ "action": "x", "details": "y", "why": "fun" }),
    );
    w.provider.push_text("Sorry.");
    w.send("Go.");
    assert!(w.cards().is_empty());
    assert!(result_of(&w, "toolu_1").1);
}

/// A plugin `runner`, added, with the command `runner.open`.
fn runner_added(w: &World) {
    let m = parse(
        &json!({ "id": "runner", "name": "Runner", "version": "1.0.0", "api": 1,
            "contribute": { "shell.command": [
                { "id": "open", "title": "Open the runner", "link": "/w/dev/runner" } ] } })
        .to_string(),
    )
    .unwrap();
    let grant = PluginGrant::of(&m, Timestamp(0));
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    block_on(w.store.set_added_plugins(&w.slug, vec![grant])).unwrap();
}

#[test]
fn notify_shows_a_card_that_waits_for_nobody() {
    let w = world();
    runner_added(&w);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__notify",
        json!({ "title": "Build done", "body": "All 212 tests pass.",
            "action": { "label": "Open", "command": "runner.open" } }),
    );
    w.provider.push_text("Told you.");
    let run = w.send("Tell me when it is built.");

    assert_eq!(result_of(&w, "toolu_1"), ("Shown.".into(), false));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let card = w.cards().into_iter().next().unwrap();
    assert_eq!(card.kind(), "notification");
    assert_eq!(card.status, None);
    assert_eq!(card.fallback, "Build done. All 212 tests pass.");
    assert_eq!(
        card.tool_call_id.as_ref().map(|t| t.0.as_str()),
        Some("toolu_1")
    );
    match &card.body {
        CardBody::Notification(d) => assert!(matches!(
            &d.action,
            Some(NotifyAction::Command { command, .. }) if command == "runner.open"
        )),
        other => panic!("{other:?}"),
    }

    // The person presses the button: the outcome is recorded, the turn is not touched.
    assert_eq!(
        block_on(w.engine.answer_card(&card.id, &CardAnswer::Notification {})).unwrap(),
        None
    );
    let pressed = w.cards().into_iter().next().unwrap();
    assert_eq!(
        pressed.outcome,
        Some(CardOutcome::Notification(NotificationOutcome {
            pressed: true
        }))
    );
    assert_eq!(pressed.status, None);
    // Again: nothing changes, no error.
    block_on(w.engine.answer_card(&card.id, &CardAnswer::Notification {})).unwrap();
    let back: crate::card::Card =
        serde_json::from_value(serde_json::to_value(&pressed).unwrap()).unwrap();
    assert_eq!(back, pressed);
}

#[test]
fn notify_refuses_an_unknown_command_and_a_card_without_a_button_takes_no_press() {
    let w = world();
    runner_added(&w);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__notify",
        json!({ "title": "t", "action": { "label": "Go", "command": "runner.close" } }),
    );
    w.provider.push_tool_call(
        "toolu_2",
        "papote__notify",
        json!({ "title": "t", "action": { "label": "Go", "link": "https://evil.example" } }),
    );
    w.provider
        .push_tool_call("toolu_3", "papote__notify", json!({ "title": "Plain" }));
    w.provider.push_text("Done.");
    w.send("Notify.");

    assert_eq!(
        result_of(&w, "toolu_1"),
        ("unknown command: runner.close".into(), true)
    );
    assert_eq!(result_of(&w, "toolu_2"), ("invalid link".into(), true));
    let cards = w.cards();
    assert_eq!(cards.len(), 1);
    let refused = block_on(
        w.engine
            .answer_card(&cards[0].id, &CardAnswer::Notification {}),
    );
    assert!(
        matches!(refused, Err(EngineError::Invalid(_))),
        "{refused:?}"
    );
}

#[test]
fn notify_is_limited_to_five_a_minute_per_conversation() {
    let w = world();
    for i in 0..6 {
        w.provider.push_tool_call(
            &format!("toolu_{i}"),
            "papote__notify",
            json!({ "title": format!("n{i}") }),
        );
    }
    w.provider.push_text("Done.");
    w.send("Spam me.");
    for i in 0..5 {
        assert!(!result_of(&w, &format!("toolu_{i}")).1, "{i}");
    }
    assert_eq!(result_of(&w, "toolu_5"), (RATE_LIMITED.into(), true));
    assert_eq!(w.cards().len(), 5);

    w.clock.advance(60_000);
    w.provider
        .push_tool_call("toolu_6", "papote__notify", json!({ "title": "later" }));
    w.provider.push_text("Done.");
    w.send("Once more.");
    assert!(!result_of(&w, "toolu_6").1);
}

/// The plugins' snapshot of a workspace where the Runner's view says whether `Cargo.toml`
/// exists and holds its setting `mode`.
fn runner_view(cargo_toml: bool, mode: &str) -> crate::plugin::view::PluginsSnapshot {
    let view = json!({
        "id": "runner", "name": "Runner", "version": "1.0.0", "description": "",
        "keywords": [], "warnings": [], "added": null, "host": [], "unusableHere": [],
        "requiredBy": [], "state": "idle", "error": null, "tabs": [], "status": [],
        "cards": [], "panes": [], "commands": [], "menus": [], "viewers": [], "search": [],
        "links": [], "workspaceHas": { "Cargo.toml": cargo_toml },
        "settings": { "file": "", "values": { "mode": mode }, "overridden": [], "issues": [] }
    });
    serde_json::from_value(json!({ "plugins": { "runner": view } })).unwrap()
}

#[test]
fn notify_refuses_a_command_whose_when_is_false_where_the_core_can_judge_it() {
    let w = world();
    let m = parse(
        &json!({ "id": "runner", "name": "Runner", "version": "1.0.0", "api": 1,
            "settings": { "mode": { "type": "string", "default": "auto", "title": "Mode" } },
            "contribute": { "shell.command": [
                { "id": "build", "title": "Build", "link": "/w/dev/runner",
                  "when": { "workspaceHas": ["Cargo.toml"], "setting": { "mode": "auto" } } },
                { "id": "open", "title": "Open", "link": "/w/dev/runner",
                  "when": { "file": "**/*.rs" } } ] } })
        .to_string(),
    )
    .unwrap();
    let grant = PluginGrant::of(&m, Timestamp(0));
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    block_on(w.store.set_added_plugins(&w.slug, vec![grant])).unwrap();
    let build = json!({ "title": "t", "action": { "label": "Go", "command": "runner.build" } });
    let open = json!({ "title": "t", "action": { "label": "Go", "command": "runner.open" } });

    for (id, cargo_toml, mode) in [("no_file", false, "auto"), ("other_mode", true, "manual")] {
        w.plugins.set_snapshot(runner_view(cargo_toml, mode));
        w.provider
            .push_tool_call(id, "papote__notify", build.clone());
        w.provider.push_text("Done.");
        w.send("Notify.");
        assert_eq!(
            result_of(&w, id),
            ("unknown command: runner.build".into(), true)
        );
    }
    w.plugins.set_snapshot(runner_view(true, "auto"));
    w.provider.push_tool_call("holds", "papote__notify", build);
    // `file` is the shell's to judge, when the button is pressed.
    w.provider.push_tool_call("file", "papote__notify", open);
    w.provider.push_text("Done.");
    w.send("Notify.");
    assert_eq!(result_of(&w, "holds"), ("Shown.".into(), false));
    assert_eq!(result_of(&w, "file"), ("Shown.".into(), false));
}
