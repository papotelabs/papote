//! `papote.set_prepared` and the approval level: judged as
//! `settings.change:preparedConversations`, it waits on the gate's card at *Ask every* and
//! *Ask for shells* and goes through at *Only most important* and *Never ask*; a prompt that
//! names any `env.*` asks on every level that asks at all, an Allow row of the person's
//! included; a Deny refuses, also one added while the card waited; a decline changes nothing.

use super::World;
use super::confirm_notify::result_of;
use super::prepared_core_tools::{answer, call, stored, world_in, world_with_level};
use crate::approval_levels::LevelStore;
use crate::card::CardBody;
use crate::choice::ApprovalMode;
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{ApprovalLevel, Item, Preset, Rule, SizeCondition, State};
use crate::prepared_tools::{CHANGE_ACT, SET_PREPARED};
use serde_json::{Value, json};

/// A call adding one preset of the person's own whose prompt is `prompt`.
fn add(prompt: &str) -> Value {
    json!({ "presets": [{ "preset": { "places": ["start"], "title": "Db", "prompt": prompt } }] })
}

/// `level` with a first rule of `state` for the act.
fn with_rule(preset: Preset, state: State) -> ApprovalLevel {
    let mut level = ApprovalLevel::preset(preset);
    level.id = "mine".into();
    level.name = "Mine".into();
    level.rules.insert(
        0,
        Rule {
            item: Item::parse(CHANGE_ACT).unwrap(),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        },
    );
    level
}

/// Sends the call and answers whether it waits on a card.
fn asks(w: &World, input: Value) -> bool {
    call(w, "t1", SET_PREPARED, input);
    w.provider.push_text("Done.");
    let run = w.send("Go.");
    w.turn(&run).status == TurnStatus::Waiting
}

#[test]
fn a_change_asks_where_the_level_asks_about_settings() {
    for (mode, asked) in [
        (ApprovalMode::AskEvery, true),
        (ApprovalMode::AskLarge, true),
        (ApprovalMode::ImportantOnly, false),
        (ApprovalMode::Never, false),
    ] {
        let w = world_in(mode.clone());
        assert_eq!(asks(&w, add("Plan")), asked, "{mode:?}");
        assert_eq!(stored(&w).len(), usize::from(!asked), "{mode:?}");
    }
}

#[test]
fn an_env_variable_asks_on_every_level_that_asks_at_all() {
    let env = add("Check {{ env.DATABASE_URL }}");
    let w = world_in(ApprovalMode::ImportantOnly);
    assert!(asks(&w, env.clone()), "Only most important asks");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert!(
        data.details.contains("**Env variables**"),
        "{}",
        data.details
    );
    assert!(
        data.details.contains("` DATABASE_URL `"),
        "{}",
        data.details
    );
    assert!(stored(&w).is_empty(), "nothing before the answer");
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(stored(&w).len(), 1);

    let (w, _) = world_with_level(with_rule(Preset::OnlyMostImportant, State::Allow));
    assert!(
        asks(&w, env.clone()),
        "an Allow row of the person's does not skip it"
    );

    let (w, _) = world_with_level(with_rule(Preset::OnlyMostImportant, State::Allow));
    assert!(
        !asks(&w, add("Plan")),
        "without env the Allow row lets it through"
    );

    let w = world_in(ApprovalMode::Never);
    assert!(!asks(&w, env), "a level that never asks saves with no card");
    assert_eq!(stored(&w).len(), 1);
}

#[test]
fn an_env_name_kept_from_the_saved_preset_asks_too() {
    let w = world_in(ApprovalMode::ImportantOnly);
    assert!(asks(&w, add("{{ env.DATABASE_URL }}")));
    answer(&w, ConfirmChoice::Confirm, None);
    let same = json!({ "presets": [{ "id": "own.1", "preset": { "places": ["start"],
        "title": "Renamed", "prompt": "{{ env.DATABASE_URL }}" } }] });
    call(&w, "t2", SET_PREPARED, same);
    w.provider.push_text("Done.");
    let run = w.send("Rename it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
}

#[test]
fn a_deny_refuses_with_no_card_and_no_write() {
    let (w, _) = world_with_level(with_rule(Preset::NeverAsk, State::Deny));
    assert!(!asks(&w, add("Plan")));
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error && text.starts_with("refused by the agent's approval level"),
        "{text}"
    );
    assert!(w.cards().is_empty());
    assert!(stored(&w).is_empty());
}

#[test]
fn a_decline_changes_nothing() {
    let w = world_in(ApprovalMode::AskEvery);
    assert!(asks(&w, add("Plan")));
    answer(&w, ConfirmChoice::Decline, Some("Not now."));
    assert!(stored(&w).is_empty());
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.contains("declined"), "{text}");
}

#[test]
fn a_deny_added_while_the_card_waited_refuses_it() {
    let (w, levels) = world_with_level(with_rule(Preset::AskEvery, State::Ask));
    assert!(asks(&w, add("Plan")));
    let denied = with_rule(Preset::AskEvery, State::Deny);
    block_on(levels.save_level(&w.scope(), &denied)).unwrap();
    answer(&w, ConfirmChoice::Confirm, None);
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error && text.contains("denied while the card waited"),
        "{text}"
    );
    assert!(stored(&w).is_empty());
}
