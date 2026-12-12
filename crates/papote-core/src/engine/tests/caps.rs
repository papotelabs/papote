//! The per-turn cap: max steps and max cost, `budget-paused` with `scope: "turn"`.

use super::world;
use crate::card::{BudgetChoice, BudgetScope, CardAnswer, CardBody, CardStatus, TurnCap};
use crate::conversation::{ConversationState, SettingsPatch, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::{Script, block_on};
use crate::provider::{ProviderEvent, Usage};
use serde_json::json;

fn unknown_call(n: u32) -> Script {
    Script::Stream(vec![
        Ok(ProviderEvent::ToolCall {
            id: format!("toolu_{n}"),
            name: "nope__x".into(),
            input: json!({}),
        }),
        Ok(ProviderEvent::Usage(Usage {
            input_tokens: 100,
            ..Default::default()
        })),
        Ok(ProviderEvent::Finished("tool_use".into())),
    ])
}

#[test]
fn the_step_cap_pauses_and_continue_once_allows_another_round() {
    let w = world();
    let patch = SettingsPatch {
        max_steps_per_turn: Some(2),
        max_cost_per_turn: None,
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    w.provider.push(unknown_call(1));
    w.provider.push(unknown_call(2));
    let run = w.send("loop");

    assert_eq!(w.provider.requests().len(), 2);
    let card = w.pending_card();
    let CardBody::BudgetPaused(data) = &card.body else {
        panic!("not budget-paused")
    };
    assert_eq!(data.scope, BudgetScope::Turn);
    assert_eq!(data.cap, Some(TurnCap::Steps));
    assert_eq!((data.spent, data.limit), (2.0, 2.0));
    assert_eq!(data.currency, None);
    assert_eq!(
        card.fallback,
        "Turn cap reached: 2 of 2 steps. Turn paused."
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);

    w.provider.push(unknown_call(3));
    w.provider.push_text("done");
    let go = CardAnswer::BudgetPaused {
        choice: BudgetChoice::ContinueOnce,
    };
    block_on(w.engine.answer_card(&card.id, &go)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.turn(&run).steps, 4);
    assert_eq!(w.turn(&run).step_allowance, 4);
}

#[test]
fn the_cost_cap_pauses_and_stop_ends_the_turn() {
    let w = world();
    // 100 input tokens at $1/MTok = 100 micros; the cap is 50 micros.
    let patch = SettingsPatch {
        max_steps_per_turn: None,
        max_cost_per_turn: Some(0.00005),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    w.provider.push(unknown_call(1));
    let run = w.send("spend");

    let card = w.pending_card();
    let CardBody::BudgetPaused(data) = &card.body else {
        panic!("not budget-paused")
    };
    assert_eq!(data.cap, Some(TurnCap::Cost));
    assert_eq!(data.currency.as_deref(), Some("USD"));
    assert_eq!(data.spent, 0.0001);

    let stop = CardAnswer::BudgetPaused {
        choice: BudgetChoice::Stop,
    };
    assert_eq!(
        block_on(w.engine.answer_card(&card.id, &stop)).unwrap(),
        None
    );
    assert_eq!(w.cards()[0].status, Some(CardStatus::Expired));
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);

    // The next turn starts from the saved history.
    w.provider.push_text("ok");
    w.send("next");
    let last = w.provider.requests().pop().unwrap();
    assert_eq!(
        last.messages.len(),
        4,
        "user, assistant call, its result, user"
    );
}

#[test]
fn settings_are_checked() {
    let w = world();
    let zero = SettingsPatch {
        max_steps_per_turn: Some(0),
        max_cost_per_turn: None,
        ..Default::default()
    };
    assert!(matches!(
        block_on(w.engine.set_settings(&w.slug, &zero)),
        Err(EngineError::Invalid(_))
    ));
    let negative = SettingsPatch {
        max_steps_per_turn: None,
        max_cost_per_turn: Some(-1.0),
        ..Default::default()
    };
    assert!(block_on(w.engine.set_settings(&w.slug, &negative)).is_err());
    let snap = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert_eq!(snap.workspace.settings.max_steps_per_turn, 100);
    assert_eq!(snap.workspace.settings.max_cost_per_turn, 5.0);
    assert_eq!(snap.conversations.len(), 1);
}
