//! The `turn-failed` card's answers: **Switch model** retries on the model picked, a plain
//! **Retry** is refused on `context-full`, and **Stop** is recorded as `stopped`.

use super::{World, world};
use crate::card::{
    Card, CardAnswer, CardOutcome, CardStatus, Choice, ChoiceOutcome, TurnFailedChoice,
};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::{Script, block_on};
use crate::ids::RunId;
use crate::provider::{ProviderError, ProviderErrorKind};

fn answer(choice: TurnFailedChoice, model: Option<&str>) -> CardAnswer {
    CardAnswer::TurnFailed {
        choice,
        provider: None,
        model: model.map(str::to_owned),
    }
}

/// A turn whose call failed with `kind`, waiting on its card.
fn failed(w: &World, kind: ProviderErrorKind) -> (RunId, Card) {
    w.provider
        .push(Script::Refuse(ProviderError::new(kind, "it failed")));
    let run = w.send("hi");
    (run, w.pending_card())
}

#[test]
fn switch_model_sets_the_model_and_retries_on_it() {
    let w = world();
    let (run, card) = failed(&w, ProviderErrorKind::Unavailable);
    assert_eq!(w.provider.requests()[0].model, "fake-model");

    w.provider.push_text("hello");
    let switch = answer(TurnFailedChoice::SwitchModel, Some("fake-small"));
    let again = block_on(w.engine.answer_card(&card.id, &switch))
        .unwrap()
        .expect("Switch model resumes the turn");
    assert_eq!(w.conversation().model, "fake-small");
    let card = w.cards().pop().unwrap();
    assert_eq!(card.status, Some(CardStatus::Answered));
    assert_eq!(
        card.outcome,
        Some(CardOutcome::Choice(ChoiceOutcome {
            choice: Choice::Switched,
            model: Some("fake-small".into()),
        }))
    );

    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.provider.requests()[1].model, "fake-small");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn switch_model_refuses_an_unknown_or_missing_model_and_keeps_the_card() {
    let w = world();
    let (_, card) = failed(&w, ProviderErrorKind::Unavailable);
    let unknown = answer(TurnFailedChoice::SwitchModel, Some("no-such-model"));
    let err = block_on(w.engine.answer_card(&card.id, &unknown)).unwrap_err();
    assert!(
        matches!(&err, EngineError::Invalid(m) if m.contains("has no model \"no-such-model\"")),
        "{err:?}"
    );
    let missing = answer(TurnFailedChoice::SwitchModel, None);
    assert!(matches!(
        block_on(w.engine.answer_card(&card.id, &missing)),
        Err(EngineError::Invalid(_))
    ));
    let elsewhere = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::SwitchModel,
        provider: Some("nowhere".into()),
        model: Some("fake-small".into()),
    };
    assert!(matches!(
        block_on(w.engine.answer_card(&card.id, &elsewhere)),
        Err(EngineError::Invalid(_))
    ));
    // A model with another button is refused, not ignored.
    let stray = answer(TurnFailedChoice::Retry, Some("fake-small"));
    assert!(matches!(
        block_on(w.engine.answer_card(&card.id, &stray)),
        Err(EngineError::Invalid(_))
    ));
    assert_eq!(w.conversation().model, "fake-model");
    assert_eq!(w.pending_card().id, card.id, "the card still waits");
}

#[test]
fn context_full_refuses_retry_but_takes_switch_model() {
    let w = world();
    let (run, card) = failed(&w, ProviderErrorKind::ContextFull);
    let retry = answer(TurnFailedChoice::Retry, None);
    let err = block_on(w.engine.answer_card(&card.id, &retry)).unwrap_err();
    assert!(
        matches!(&err, EngineError::Invalid(m) if m.contains("no longer fits")),
        "{err:?}"
    );
    assert_eq!(w.pending_card().id, card.id);

    // The core knows no context windows: any offered model is taken.
    w.provider.push_text("fits now");
    let switch = answer(TurnFailedChoice::SwitchModel, Some("fake-small"));
    let again = block_on(w.engine.answer_card(&card.id, &switch))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn stop_expires_the_card_with_the_outcome_stopped() {
    let w = world();
    let (run, card) = failed(&w, ProviderErrorKind::Unavailable);
    let stop = answer(TurnFailedChoice::Stop, None);
    assert_eq!(
        block_on(w.engine.answer_card(&card.id, &stop)).unwrap(),
        None
    );
    let card = w.cards().pop().unwrap();
    assert_eq!(card.status, Some(CardStatus::Expired));
    assert_eq!(
        card.outcome,
        Some(CardOutcome::Choice(ChoiceOutcome {
            choice: Choice::Stopped,
            model: None,
        }))
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn the_switched_outcome_reads_back_from_its_json() {
    let switched = CardOutcome::Choice(ChoiceOutcome {
        choice: Choice::Switched,
        model: Some("fake-small".into()),
    });
    let json = serde_json::to_value(&switched).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "choice": "switched", "model": "fake-small" })
    );
    assert_eq!(
        serde_json::from_value::<CardOutcome>(json).unwrap(),
        switched
    );
    let stopped = serde_json::to_value(CardOutcome::Choice(ChoiceOutcome {
        choice: Choice::Stopped,
        model: None,
    }))
    .unwrap();
    assert_eq!(stopped, serde_json::json!({ "choice": "stopped" }));
    let answer: CardAnswer = serde_json::from_value(serde_json::json!({
        "kind": "turn-failed", "choice": "switch-model", "provider": "fake", "model": "fake-small"
    }))
    .unwrap();
    assert_eq!(
        answer,
        CardAnswer::TurnFailed {
            choice: TurnFailedChoice::SwitchModel,
            provider: Some("fake".into()),
            model: Some("fake-small".into()),
        }
    );
}
