//! A PAME change made while a turn runs ("hot switch", [`crate::choice_switch`]): the approval
//! level judges the turn's next act, a nested run's included, both ways; a model or an effort
//! is taken by the next model call; a provider, or anything on an outside agent, waits for the
//! next turn, and the answer says so.

use super::call_agent::{call, world_with_helper};
use super::confirm_notify::result_of;
use super::outside::cc;
use super::outside_fake::Do;
use super::{World, both, config, world};
use crate::choice::{ApprovalMode, ChoicePatch, Effort};
use crate::choice_switch::ChoiceField;
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::engine::{Engine, Ports};
use crate::fakes::{Script, ScriptedProvider, block_on};
use crate::provider::ProviderEvent;
use crate::providers::Providers;
use serde_json::{Value, json};
use std::future::poll_fn;
use std::sync::Arc;
use std::task::Poll;

fn patch(v: Value) -> ChoicePatch {
    serde_json::from_value(v).unwrap()
}

/// A model call that waits once, then makes one tool call: the person's change gets in while
/// it answers.
fn paused_call(id: &str, name: &str, input: Value) -> Script {
    Script::Paused(vec![
        Ok(ProviderEvent::ToolCall {
            id: id.into(),
            name: name.into(),
            input,
        }),
        Ok(ProviderEvent::Finished("tool_use".into())),
    ])
}

/// Ready once `done` holds, polled again at each turn of the test's executor.
async fn until(done: impl Fn() -> bool) {
    poll_fn(|cx| {
        if done() {
            Poll::Ready(())
        } else {
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await;
}

/// Sends `text`, and makes `change` once the turn's model call number `calls` was sent:
/// the turn is driven meanwhile. What `choose_live` answered.
fn change_during(
    w: &World,
    text: &str,
    calls: usize,
    change: Value,
) -> (crate::ids::RunId, crate::engine::Chosen) {
    let run = block_on(w.engine.send(&w.conv, text)).unwrap();
    let chosen = async {
        until(|| w.provider.requests().len() >= calls).await;
        w.engine.choose_live(&w.conv, &patch(change)).await
    };
    let (driven, chosen) = both(w.engine.drive(&run), chosen);
    driven.unwrap();
    (run, chosen.unwrap())
}

fn decline(w: &World) {
    let answer = crate::card::CardAnswer::Confirmation {
        choice: ConfirmChoice::Decline,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let card = w.pending_card();
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

#[test]
fn a_looser_level_chosen_during_a_turn_lets_its_next_act_through_without_a_card() {
    // Only most important asks before a change of setting; Never ask does not.
    let w = world();
    let raise = json!({ "maxCostPerTurn": 20 });
    w.provider
        .push(paused_call("t1", "papote__set_settings", raise));
    w.provider.push_text("Raised.");
    let (run, chosen) = change_during(&w, "Raise the cap.", 1, json!({ "approvalMode": "never" }));
    assert!(chosen.next_turn.is_empty(), "a level is always taken");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert!(!result_of(&w, "t1").1, "{}", result_of(&w, "t1").0);
    assert_eq!(w.conversation().approval_mode, ApprovalMode::Never);
}

#[test]
fn a_stricter_level_chosen_during_a_turn_makes_its_next_act_ask() {
    let w = world();
    block_on(
        w.engine
            .choose(&w.conv, &patch(json!({ "approvalMode": "never" }))),
    )
    .unwrap();
    let raise = json!({ "maxCostPerTurn": 20 });
    w.provider
        .push(paused_call("t1", "papote__set_settings", raise));
    w.provider.push_text("Left it.");
    let (run, _) = change_during(
        &w,
        "Raise the cap.",
        1,
        json!({ "approvalMode": "ask-every" }),
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "Ask every asks");
    let card = w.pending_card();
    assert_eq!(card.turn_id, run);
    decline(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(result_of(&w, "t1").1, "declined");
}

#[test]
fn a_nested_run_follows_its_conversations_level_changed_during_the_turn() {
    // The conversation never asks: the call of the helper goes through, then the person asks
    // for every act while the helper answers, and its own act waits on a card.
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("helper", "Raise the cap.", "nested"),
    );
    let raise = json!({ "maxCostPerTurn": 20 });
    w.provider
        .push(paused_call("n1", "papote__set_settings", raise));
    let (run, _) = change_during(
        &w,
        "Get the cap raised.",
        2,
        json!({ "approvalMode": "ask-every" }),
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    assert_ne!(card.turn_id, run, "the helper's own act asks");
}

#[test]
fn a_model_or_effort_change_during_a_turn_is_taken_by_its_next_model_call() {
    let w = world();
    w.provider
        .push(paused_call("t1", "papote__no_such_tool", json!({})));
    w.provider.push_text("Done.");
    let (run, chosen) = change_during(&w, "Go.", 1, json!({ "effort": "low" }));
    assert!(chosen.next_turn.is_empty(), "{:?}", chosen.next_turn);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let sent = w.provider.requests();
    assert_eq!((sent[0].effort, sent[1].effort), (None, Some(Effort::Low)));

    w.provider
        .push(paused_call("t2", "papote__no_such_tool", json!({})));
    w.provider.push_text("Done.");
    let (_, chosen) = change_during(&w, "Again.", 3, json!({ "model": "fake-small" }));
    assert!(chosen.next_turn.is_empty());
    let sent = w.provider.requests();
    assert_eq!(sent[2].model, "fake-model");
    assert_eq!(sent[3].model, "fake-small", "the next model call's");
    assert_eq!(w.conversation().model, "fake-small");
}

#[test]
fn a_provider_change_during_a_turn_waits_for_the_next_turn_and_says_so() {
    let w = world();
    let other = Arc::new(ScriptedProvider::named("other"));
    let engine = Engine::new(
        Ports {
            store: w.store.clone(),
            providers: Providers::new(w.provider.clone(), "fake-model")
                .with(other.clone(), "fake-small")
                .into(),
            plugins: w.plugins.clone(),
            clock: w.clock.clone(),
            ids: w.ids.clone(),
            sink: w.sink.clone(),
        },
        config(),
    );
    w.provider
        .push(paused_call("t1", "papote__no_such_tool", json!({})));
    w.provider.push_text("Done.");
    let run = block_on(engine.send(&w.conv, "Go.")).unwrap();
    let chosen = async {
        until(|| !w.provider.requests().is_empty()).await;
        engine
            .choose_live(&w.conv, &patch(json!({ "provider": "other" })))
            .await
    };
    let (driven, chosen) = both(engine.drive(&run), chosen);
    driven.unwrap();
    assert_eq!(chosen.unwrap().next_turn, [ChoiceField::Provider]);
    assert_eq!(
        w.provider.requests().len(),
        2,
        "the turn stayed on its provider"
    );
    assert!(other.requests().is_empty());
    assert_eq!(w.conversation().provider, "other", "saved");

    other.push_text("From the other one.");
    let next = block_on(engine.send(&w.conv, "Hi")).unwrap();
    block_on(engine.drive(&next)).unwrap();
    assert_eq!(other.requests().len(), 1, "the next turn's");
}

#[test]
fn an_outside_agent_keeps_its_model_until_the_next_turn_and_the_answer_says_so() {
    let w = cc();
    w.agent.script(vec![
        Do::Start("default"),
        Do::Yield,
        Do::Step,
        Do::Text("Hi."),
        Do::EndStep,
        Do::Finish,
    ]);
    let run = block_on(w.engine.send(&w.conv, "Hello")).unwrap();
    let chosen = async {
        until(|| !w.agent.requests().is_empty()).await;
        w.engine
            .choose_live(
                &w.conv,
                &patch(json!({ "model": "blind", "effort": "low" })),
            )
            .await
    };
    let (driven, chosen) = both(w.engine.drive(&run), chosen);
    driven.unwrap();
    assert_eq!(
        chosen.unwrap().next_turn,
        [ChoiceField::Model, ChoiceField::Effort]
    );
    assert_eq!(w.agent.requests()[0].model, "default");
    assert_eq!(w.conversation().model, "blind", "saved");

    w.agent.script(vec![Do::Start("blind"), Do::Finish]);
    w.send("Again");
    assert_eq!(w.agent.requests()[1].model, "blind", "the next turn's");
}
