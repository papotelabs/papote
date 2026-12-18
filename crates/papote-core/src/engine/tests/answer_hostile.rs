//! `answer_card` against answers that must change nothing: a card that does not exist, a card
//! settled by Stop, a budget card answered as another kind, and a second answer.

use super::{ask_input, world};
use crate::card::{BudgetChoice, CardAnswer, CardStatus, QuestionAnswer, TurnFailedChoice};
use crate::conversation::{ConversationState, SettingsPatch, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::CardId;
use serde_json::json;

fn dismiss() -> CardAnswer {
    CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec![],
            other: None,
            notes: None,
            dismissed: true,
            attachments: vec![],
        }],
    }
}

#[test]
fn an_unknown_card_is_not_found() {
    let w = world();
    let id = CardId::parse("k_01JD3X9A2K0000000000000099").unwrap();
    let err = block_on(w.engine.answer_card(&id, &dismiss())).unwrap_err();
    assert!(matches!(err, EngineError::NotFound { .. }), "{err:?}");
}

#[test]
fn a_card_settled_by_stop_takes_no_answer() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Pick.");
    let card = w.pending_card();
    block_on(w.engine.stop(&w.conv)).unwrap();
    let err = block_on(w.engine.answer_card(&card.id, &dismiss())).unwrap_err();
    assert!(matches!(err, EngineError::Conflict(_)), "{err:?}");
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
}

#[test]
fn a_budget_card_answered_as_another_kind_changes_nothing_and_stop_ends_it_once() {
    let w = world();
    let patch = SettingsPatch {
        max_steps_per_turn: Some(1),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    w.provider.push_tool_call("toolu_1", "nope__x", json!({}));
    let run = w.send("loop");
    let card = w.pending_card();
    let allowance = w.turn(&run).step_allowance;
    for wrong in [
        dismiss(),
        CardAnswer::TurnFailed {
            choice: TurnFailedChoice::Resume,
            provider: None,
            model: None,
        },
        CardAnswer::Lessons { lessons: vec![] },
    ] {
        let err = block_on(w.engine.answer_card(&card.id, &wrong)).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{err:?}");
    }
    assert_eq!(w.pending_card().id, card.id);
    assert_eq!(w.turn(&run).step_allowance, allowance, "no cap raised");

    let stop = CardAnswer::BudgetPaused {
        choice: BudgetChoice::Stop,
    };
    assert_eq!(
        block_on(w.engine.answer_card(&card.id, &stop)).unwrap(),
        None
    );
    let settled = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    assert_eq!(settled.status, Some(CardStatus::Expired));
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    // Neither Stop again nor Continue once revives it.
    let go = CardAnswer::BudgetPaused {
        choice: BudgetChoice::ContinueOnce,
    };
    for again in [stop, go] {
        let err = block_on(w.engine.answer_card(&card.id, &again)).unwrap_err();
        assert!(matches!(err, EngineError::Conflict(_)), "{err:?}");
    }
    assert_eq!(w.turn(&run).step_allowance, allowance);
}
