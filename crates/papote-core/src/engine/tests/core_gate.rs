//! The core tools that change conversations are judged as `tool:<name>` at their size: at a
//! level that asks, `papote.delete_conversation` waits on the gate's card and runs once the person
//! confirms it (*Only most important* included, since it is large, unless an Allow row of the
//! person's own covers it); at *Never ask* it runs with no card; a Deny refuses it with no card.

use super::World;
use super::agents::start_with;
use super::confirm_notify::result_of;
use super::set_conversation_state::{agents_naming, another};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource};
use crate::conversation::TurnStatus;
use crate::delete_conversation::DELETE_CONVERSATION;
use crate::fakes::block_on;
use crate::permission_items::{ApprovalLevel, Item, Preset, Rule, SizeCondition, State};
use crate::store::Store;
use serde_json::json;
use std::sync::Arc;

/// A world on Papote's own levels as shipped, in `mode`, with the agent that names the tool.
fn world_in(mode: ApprovalMode, levels: Arc<MemoryLevels>) -> World {
    let (mut w, files) = agents_naming(DELETE_CONVERSATION);
    w.engine = w.restarted().with_agent_files(files).with_levels(levels);
    start_with(&mut w, "named");
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

fn delete_it(w: &World) -> crate::ids::ConversationId {
    let other = another(w, "Old notes");
    w.provider.push_tool_call(
        "t1",
        "papote__delete_conversation",
        json!({ "conversation": other.as_str() }),
    );
    w.provider.push_text("Done.");
    other
}

#[test]
fn a_level_that_asks_holds_the_delete_on_a_gate_card_until_confirmed() {
    let w = world_in(ApprovalMode::AskLarge, Arc::default());
    let other = delete_it(&w);
    let run = w.send("Delete it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some(DELETE_CONVERSATION));
    // It names the conversation by its title, not only its id.
    assert_eq!(data.action, "Delete the conversation “Old notes”");
    assert!(data.details.contains("Old notes"), "{}", data.details);
    assert!(block_on(w.store.conversation(&other)).unwrap().is_some());

    let yes = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &yes))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(block_on(w.store.conversation(&other)).unwrap().is_none());
}

#[test]
fn never_ask_deletes_with_no_card() {
    let w = world_in(ApprovalMode::Never, Arc::default());
    let other = delete_it(&w);
    let run = w.send("Delete it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty());
    assert!(block_on(w.store.conversation(&other)).unwrap().is_none());
}

#[test]
fn only_most_important_asks_before_a_large_core_tool_unless_a_row_allows_it() {
    // Large, and only Everything else allows it: the card is shown.
    let w = world_in(ApprovalMode::ImportantOnly, Arc::default());
    let other = delete_it(&w);
    let run = w.send("Delete it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.pending_card().kind(), "confirmation");
    assert!(block_on(w.store.conversation(&other)).unwrap().is_some());

    // An Allow row of the person's own lets it through with no card.
    let levels = Arc::new(MemoryLevels::default());
    let mut mine = ApprovalLevel::preset(Preset::OnlyMostImportant);
    mine.id = "mine".into();
    mine.name = "Mine".into();
    mine.rules.insert(
        0,
        Rule {
            item: Item::parse(&format!("tool:{DELETE_CONVERSATION}")).unwrap(),
            size: SizeCondition::Any,
            state: State::Allow,
            once_a_turn: false,
        },
    );
    let (mut w, files) = agents_naming(DELETE_CONVERSATION);
    block_on(levels.save_level(&w.scope(), &mine)).unwrap();
    w.engine = w.restarted().with_agent_files(files).with_levels(levels);
    start_with(&mut w, "named");
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("mine").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let other = delete_it(&w);
    let run = w.send("Delete it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert!(block_on(w.store.conversation(&other)).unwrap().is_none());
}

#[test]
fn a_deny_refuses_the_delete_with_no_card() {
    let levels = Arc::new(MemoryLevels::default());
    let mut level = ApprovalLevel::preset(Preset::NeverAsk);
    level.id = "custom".into();
    level.name = "Custom".into();
    level.rules.insert(
        0,
        Rule {
            item: Item::parse(&format!("tool:{DELETE_CONVERSATION}")).unwrap(),
            size: SizeCondition::Any,
            state: State::Deny,
            once_a_turn: false,
        },
    );
    let (w, files) = agents_naming(DELETE_CONVERSATION);
    block_on(levels.save_level(&w.scope(), &level)).unwrap();
    let mut w = w;
    w.engine = w.restarted().with_agent_files(files).with_levels(levels);
    start_with(&mut w, "named");
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("custom").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let other = delete_it(&w);
    w.send("Delete it.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.contains("not allowed"), "{text}");
    assert!(w.cards().is_empty());
    assert!(block_on(w.store.conversation(&other)).unwrap().is_some());
}
