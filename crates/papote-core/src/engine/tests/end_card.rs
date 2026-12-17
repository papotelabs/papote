//! `conversation.end` with a plugin's pending card (`end_through_card`): the end dialog a
//! choice of the folder maker's `confirm.ask` opened. The filler's `end` is not called (its
//! plugin is busy in the waiting tool call); the card is answered with the pick and the
//! dialog's options, and the conversation ends, its saved folder cleared, when the turn
//! completes with that call's result not an error.

use super::end::{calls_of, with_folder};
use super::{World, both};
use crate::card::{Card, CardAnswer, CardBody, CardOutcome, CardStatus, TurnFailedChoice};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::{Script, block_on};
use crate::ids::{CardId, RunId};
use crate::message::{MessageStatus, Role};
use crate::plugin::confirm_ask::{CANCELLED, ConfirmAskAnswer, ConfirmAskParams};
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::working_folder_end::EndPlan;
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent, ToolSpec};
use serde_json::{Value, json};
use std::future::poll_fn;
use std::sync::{Arc, Mutex};
use std::task::Poll;

pub(super) type Answers = Arc<Mutex<Vec<ConfirmAskAnswer>>>;

/// [`with_folder`], whose filler `wt` also offers `finish`: it asks the person with the
/// choices `merge` and `keep`, then returns a result that is an error when `fails`. The agent
/// calls it on the next turn, then says "Ended.".
pub(super) fn finishing(fails: bool) -> (World, Answers) {
    finishing_asking(fails, json!({}))
}

/// [`finishing`], the card also carrying `extra` params (`plans`).
fn finishing_asking(fails: bool, extra: Value) -> (World, Answers) {
    let (w, answers) = calling_finish(fails, extra);
    w.provider.push_text("Ended.");
    (w, answers)
}

/// [`finishing_asking`] without the agent's last answer: the caller scripts it.
fn calling_finish(fails: bool, extra: Value) -> (World, Answers) {
    let w = with_folder();
    // So the first use of `finish` asks no gate card first.
    let never = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &never)).unwrap();
    w.plugins.set_tools(vec![ToolSpec {
        name: "wt__finish".into(),
        description: "Finishes the worktree.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    let mut params = json!({ "action": "Finish the worktree", "details": "2 commits ahead.",
        "choices": [
            { "id": "merge", "title": "End and merge" },
            { "id": "keep", "title": "Keep working" },
        ] });
    params
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let answers = Answers::default();
    w.plugins.set_confirm_asking(
        w.engine.confirm_desk(),
        ConfirmAskParams::parse(&params).unwrap(),
        answers.clone(),
    );
    w.plugins.push(Ok(ToolOutcome {
        content: if fails { "merge conflicts" } else { "merged" }.into(),
        is_error: fails,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }));
    w.provider
        .push_tool_call("toolu_9", "wt__finish", json!({}));
    (w, answers)
}

/// Waits until `found` finds something in `w`, polling it.
async fn until<T>(w: &World, found: impl Fn(&World) -> Option<T>) -> T {
    poll_fn(|cx| match found(w) {
        Some(t) => Poll::Ready(t),
        None => {
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await
}

pub(super) fn pending_plugin_card(w: &World) -> Option<Card> {
    w.cards().into_iter().find(|c| {
        c.status == Some(CardStatus::Pending)
            && matches!(&c.body, CardBody::Confirmation(d) if d.source == ConfirmSource::Plugin)
    })
}

/// Runs a turn; once the plugin's card shows, runs `act` with its id while the turn waits on
/// it (the conversation's state then seen too), then lets the turn end.
pub(super) fn while_card_waits<T>(
    w: &World,
    act: impl FnOnce(&CardId) -> T,
) -> (RunId, T, ConversationState) {
    let run = block_on(w.engine.send(&w.conv, "Finish it.")).unwrap();
    let acting = async {
        let card = until(w, pending_plugin_card).await;
        let got = act(&card.id);
        (got, w.conversation().state)
    };
    let (driven, (got, seen)) = both(w.engine.drive(&run), acting);
    driven.unwrap();
    (run, got, seen)
}

fn end_with(w: &World, card: &CardId, action: &str, options: Value) -> Result<(), EngineError> {
    block_on(
        w.engine
            .end_through_card(&w.conv, action, Some(&options), card),
    )
    .map(|(conv, _)| assert_ne!(conv.state, ConversationState::Ended, "not yet"))
}

#[test]
fn the_card_is_answered_and_the_conversation_ends_when_the_turn_completes() {
    let (w, answers) = finishing(false);
    let (run, ended, seen) = while_card_waits(&w, |card| {
        end_with(&w, card, "merge", json!({ "how": "squash" }))
    });
    ended.unwrap();
    assert_ne!(seen, ConversationState::Ended, "the turn still ran");
    assert_eq!(
        serde_json::to_value(&*answers.lock().unwrap()).unwrap(),
        json!([{ "decision": "confirmed", "choice": "merge", "options": { "how": "squash" } }])
    );
    assert!(
        calls_of(&w, "worktree.end").is_empty(),
        "the plugin's tool ends, not the core"
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::Ended);
    assert_eq!(conv.working_folder, None);
    assert!(conv.own_working_folder, "kept, so a reopen makes a new one");
    let card = w
        .cards()
        .into_iter()
        .find(|c| c.tool_call_id.as_ref().is_some_and(|t| t.0 == "toolu_9"))
        .unwrap();
    assert_eq!(card.status, Some(CardStatus::Answered));
    assert!(matches!(&card.outcome,
        Some(CardOutcome::Confirmation(o)) if o.pick.as_deref() == Some("merge")));
    assert!(w.engine.permits().ends.is_empty());

    // Reopened, the next turn makes a new folder: the session forgot the old one.
    block_on(w.engine.set_state(&w.conv, ConversationState::YourTurn)).unwrap();
    w.plugins.answer_method(
        "wt",
        "worktree.create",
        Ok(super::working_folder::made(".papote/work/a-2")),
    );
    w.provider.push_text("again");
    w.send("More.");
    assert_eq!(calls_of(&w, "worktree.create").len(), 2);
}

#[test]
fn a_tool_result_that_is_an_error_does_not_end_the_conversation() {
    let (w, answers) = finishing(true);
    let (_, ended, _) = while_card_waits(&w, |card| end_with(&w, card, "merge", json!({})));
    ended.unwrap();
    assert_eq!(answers.lock().unwrap().len(), 1);
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert_eq!(
        conv.working_folder.map(|f| f.path),
        Some(".papote/work/a".into())
    );
    assert!(w.engine.permits().ends.is_empty());
}

#[test]
fn a_wrong_card_action_or_options_answer_nothing_and_cancel_answers_cancelled() {
    let (w, answers) = finishing(false);
    let (_, results, _) = while_card_waits(&w, |card| {
        let unknown = CardId::parse("k_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
        let refused = vec![
            // The filler declares `discard`, the card does not list it.
            end_with(&w, card, "discard", json!({})),
            // The card lists `keep`, the filler does not declare it.
            end_with(&w, card, "keep", json!({})),
            end_with(&w, card, "merge", json!({ "how": 3 })),
            end_with(&w, &unknown, "merge", json!({})),
        ];
        assert!(answers.lock().unwrap().is_empty(), "nothing answered");
        assert!(w.engine.permits().ends.is_empty(), "nothing marked");
        let cancel = CardAnswer::Confirmation {
            choice: ConfirmChoice::Decline,
            reason: Some(CANCELLED.into()),
            typed: None,
            pick: None,
            options: None,
        };
        let cancelled = block_on(w.engine.answer_card(card, &cancel));
        (refused, cancelled, end_with(&w, card, "merge", json!({})))
    });
    let (refused, cancelled, late) = results;
    for r in &refused[..3] {
        assert!(matches!(r, Err(EngineError::Invalid(_))), "{r:?}");
    }
    assert!(
        matches!(refused[3], Err(EngineError::NotFound { .. })),
        "{:?}",
        refused[3]
    );
    assert_eq!(cancelled.unwrap(), None);
    assert!(
        matches!(late, Err(EngineError::Conflict(_))),
        "answered: {late:?}"
    );
    assert_eq!(
        *answers.lock().unwrap(),
        [ConfirmAskAnswer::declined(CANCELLED)]
    );
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert!(conv.working_folder.is_some());
}

#[test]
fn an_ended_conversation_or_one_without_the_card_is_refused() {
    let w = with_folder();
    let unknown = CardId::parse("k_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
    let r = block_on(w.engine.end_through_card(&w.conv, "merge", None, &unknown));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
    block_on(w.engine.set_state(&w.conv, ConversationState::Ended)).unwrap();
    let r = block_on(w.engine.end_through_card(&w.conv, "merge", None, &unknown));
    assert!(matches!(r, Err(EngineError::Ended)), "{r:?}");
}

fn merge_plan() -> Value {
    json!({ "summary": "Merges **a** into main.", "warnings": [], "blockers": [],
        "options": [{ "id": "how", "title": "How", "kind": "choice", "value": "squash",
            "choices": [{ "id": "squash", "title": "Squash" }, { "id": "merge", "title": "Merge" }] }] })
}

#[test]
fn the_plan_comes_from_the_card_and_the_plugin_is_not_called() {
    let (w, _) = finishing_asking(false, json!({ "plans": { "merge": merge_plan() } }));
    let (_, results, _) = while_card_waits(&w, |card| {
        (
            block_on(w.engine.end_plan_through_card(&w.conv, "merge", card)),
            // The card lists `keep` but the filler declares no such action.
            block_on(w.engine.end_plan_through_card(&w.conv, "keep", card)),
            // Declared by the filler, not listed on the card.
            block_on(w.engine.end_plan_through_card(&w.conv, "discard", card)),
            end_with(&w, card, "merge", json!({ "how": "rebase" })),
            end_with(&w, card, "merge", json!({ "other": "x" })),
            end_with(&w, card, "merge", json!({ "how": true })),
            end_with(&w, card, "merge", json!({ "how": "merge" })),
        )
    });
    let (plan, keep, discard, bad_choice, bad_id, bad_kind, good) = results;
    let plan: EndPlan = plan.unwrap();
    assert_eq!(plan.summary, "Merges **a** into main.");
    assert_eq!(plan.options[0].id, "how");
    for r in [keep.map(|_| ()), discard.map(|_| ())] {
        assert!(matches!(r, Err(EngineError::Invalid(_))), "{r:?}");
    }
    for r in [bad_choice, bad_id, bad_kind] {
        assert!(matches!(r, Err(EngineError::Invalid(_))), "{r:?}");
    }
    good.unwrap();
    assert!(calls_of(&w, "worktree.endPlan").is_empty());
}

#[test]
fn a_card_without_a_plan_for_the_action_or_not_pending_refuses_the_plan() {
    let (w, _) = finishing(false);
    let (_, results, _) = while_card_waits(&w, |card| {
        let unknown = CardId::parse("k_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
        let got = (
            block_on(w.engine.end_plan_through_card(&w.conv, "merge", card)),
            block_on(w.engine.end_plan_through_card(&w.conv, "merge", &unknown)),
        );
        let decline = CardAnswer::Confirmation {
            choice: ConfirmChoice::Decline,
            reason: None,
            typed: None,
            pick: None,
            options: None,
        };
        block_on(w.engine.answer_card(card, &decline)).unwrap();
        got
    });
    assert!(
        matches!(results.0, Err(EngineError::Invalid(_))),
        "{:?}",
        results.0
    );
    assert!(
        matches!(results.1, Err(EngineError::NotFound { .. })),
        "{:?}",
        results.1
    );
    // The turn is over: the card was settled, no longer pending.
    let card = w
        .cards()
        .into_iter()
        .find(|c| c.tool_call_id.is_some())
        .unwrap();
    let r = block_on(w.engine.end_plan_through_card(&w.conv, "merge", &card.id));
    assert!(r.is_err(), "{r:?}");
}

#[test]
fn an_end_action_choice_confirms_only_through_conversation_end_and_declines_through_card_answer() {
    // With a stored plan for `merge`, and without.
    for extra in [json!({ "plans": { "merge": merge_plan() } }), json!({})] {
        an_end_action_choice_is_refused_by_card_answer(extra);
    }
}

fn an_end_action_choice_is_refused_by_card_answer(extra: Value) {
    let (w, answers) = finishing_asking(false, extra);
    let (_, results, _) = while_card_waits(&w, |card| {
        let answer = |choice, pick: Option<&str>| CardAnswer::Confirmation {
            choice,
            reason: None,
            typed: None,
            pick: pick.map(str::to_owned),
            options: None,
        };
        let picked = block_on(
            w.engine
                .answer_card(card, &answer(ConfirmChoice::Confirm, Some("merge"))),
        );
        let marked = w.engine.permits().ends.is_empty();
        let declined = block_on(
            w.engine
                .answer_card(card, &answer(ConfirmChoice::Decline, None)),
        );
        (picked, marked, declined)
    });
    let (picked, unmarked, declined) = results;
    assert!(matches!(picked, Err(EngineError::Invalid(_))), "{picked:?}");
    assert!(unmarked, "nothing marked to end");
    assert_eq!(declined.unwrap(), None);
    assert_eq!(answers.lock().unwrap().len(), 1, "only the decline");
    assert_eq!(
        serde_json::to_value(&answers.lock().unwrap()[0]).unwrap()["decision"],
        "declined"
    );
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert!(conv.working_folder.is_some());
}

#[test]
fn a_choice_that_is_no_end_action_is_answered_through_card_answer() {
    // `keep` is no end action of the filler, `merge` is (with a plan): `keep` is ordinary.
    let (w, answers) = finishing_asking(false, json!({ "plans": { "merge": merge_plan() } }));
    let (_, kept, _) = while_card_waits(&w, |card| {
        let keep = CardAnswer::Confirmation {
            choice: ConfirmChoice::Confirm,
            reason: None,
            typed: None,
            pick: Some("keep".into()),
            options: None,
        };
        block_on(w.engine.answer_card(card, &keep))
    });
    assert_eq!(kept.unwrap(), None);
    assert_eq!(
        serde_json::to_value(&*answers.lock().unwrap()).unwrap(),
        json!([{ "decision": "confirmed", "choice": "keep" }])
    );
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn, "not ended");
    assert!(conv.working_folder.is_some());
}

/// The agent's answer after `finish` streams "Ok" and then hangs, until stopped.
fn stopped_after_finish(fails: bool) -> World {
    let (w, _) = calling_finish(fails, json!({}));
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Ok".into(),
        ))]));
    let run = block_on(w.engine.send(&w.conv, "Finish it.")).unwrap();
    let acting = async {
        let card = until(&w, pending_plugin_card).await;
        end_with(&w, &card.id, "merge", json!({})).unwrap();
        // The final answer streams: the tool's result is saved.
        until(&w, |w| {
            w.messages()
                .iter()
                .any(|m| m.role == Role::Assistant && m.status == MessageStatus::Streaming)
                .then_some(())
        })
        .await;
        w.engine.stop(&w.conv).await
    };
    let (driven, stopped) = both(w.engine.drive(&run), acting);
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run));
    w
}

#[test]
fn a_turn_stopped_after_the_tool_removed_the_folder_clears_it() {
    let w = stopped_after_finish(false);
    let conv = w.conversation();
    assert_eq!(
        conv.state,
        ConversationState::YourTurn,
        "stopped, not ended"
    );
    assert_eq!(conv.working_folder, None);
    assert!(w.engine.permits().ends.is_empty());

    // The next turn makes a new folder: the session forgot the removed one.
    w.plugins.answer_method(
        "wt",
        "worktree.create",
        Ok(super::working_folder::made(".papote/work/a-2")),
    );
    w.provider.push_text("again");
    w.send("More.");
    assert_eq!(calls_of(&w, "worktree.create").len(), 2);
}

#[test]
fn a_turn_stopped_after_the_tool_failed_keeps_the_folder() {
    let w = stopped_after_finish(true);
    let conv = w.conversation();
    assert_eq!(
        conv.working_folder.map(|f| f.path),
        Some(".papote/work/a".into())
    );
    assert!(w.engine.permits().ends.is_empty());
}

#[test]
fn a_failed_turn_stopped_after_the_tool_removed_the_folder_clears_it_once_saved() {
    let (w, _) = calling_finish(false, json!({}));
    let down = ProviderError::new(ProviderErrorKind::Unavailable, "down");
    w.provider.push(Script::Refuse(down));
    let (run, ended, _) = while_card_waits(&w, |card| end_with(&w, card, "merge", json!({})));
    ended.unwrap();
    let failed = w.pending_card();
    assert!(matches!(failed.body, CardBody::TurnFailed(_)));
    assert!(
        !w.engine.permits().ends.is_empty(),
        "the turn has not ended"
    );
    let stop = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Stop,
        provider: None,
        model: None,
    };
    // A save that fails keeps the mark: the folder is cleared when it is tried again.
    w.store.fail_commits(true);
    assert!(block_on(w.engine.answer_card(&failed.id, &stop)).is_err());
    w.store.fail_commits(false);
    assert!(!w.engine.permits().ends.is_empty(), "kept for the retry");
    assert!(w.conversation().working_folder.is_some(), "nothing saved");
    block_on(w.engine.answer_card(&failed.id, &stop)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    let conv = w.conversation();
    assert_eq!(conv.state, ConversationState::YourTurn, "not ended");
    assert_eq!(conv.working_folder, None);
    assert!(w.engine.permits().ends.is_empty());
}
