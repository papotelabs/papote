//! `Engine::confirmation_step`: the step that holds a tool call on a `confirmation` card.

use super::world;
use crate::card::{CardBody, CardStatus};
use crate::confirm::{self, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::conversation::Turn;
use crate::engine::tools::ToolStep;
use crate::fakes::block_on;
use crate::ids::ToolCallId;
use crate::store::Store;

fn data() -> ConfirmationData {
    ConfirmationData::of(
        ConfirmSource::Gate,
        "Delete the workspace Dev".into(),
        "Its conversations move to *No workspace*.".into(),
        ConfirmWhy::HardToUndo,
    )
}

fn a_turn() -> (super::World, Turn) {
    let w = world();
    w.provider.push_text("Hello.");
    w.send("Hi.");
    let turn = block_on(w.store.turns(&w.conv))
        .unwrap()
        .into_iter()
        .next()
        .expect("a turn");
    (w, turn)
}

#[test]
fn the_step_shows_a_pending_card_of_the_call_with_the_data_and_its_plain_text() {
    let (w, turn) = a_turn();
    let call = ToolCallId("t1".into());

    let ToolStep::Show(card) = w.engine.confirmation_step(&turn, &call, data()) else {
        panic!("the step does not show a card")
    };

    assert_eq!(card.tool_call_id, Some(call));
    assert_eq!(card.turn_id, turn.id);
    assert_eq!(card.status, Some(CardStatus::Pending));
    assert_eq!(card.fallback, confirm::fallback(&data()));
    let CardBody::Confirmation(shown) = card.body else {
        panic!("not a confirmation card")
    };
    assert_eq!(shown, data());
}

#[test]
fn the_card_text_is_made_visible_like_any_core_card() {
    let (w, turn) = a_turn();
    let mut hidden = data();
    hidden.action = "Delete\u{202E} Dev".into();

    let ToolStep::Show(card) = w
        .engine
        .confirmation_step(&turn, &ToolCallId("t1".into()), hidden)
    else {
        panic!("the step does not show a card")
    };

    let CardBody::Confirmation(shown) = card.body else {
        panic!("not a confirmation card")
    };
    assert!(!shown.action.contains('\u{202E}'));
    assert!(!card.fallback.contains('\u{202E}'));
}
