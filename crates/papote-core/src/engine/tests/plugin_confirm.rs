//! A plugin's own `confirm.ask` during its tool call: the core raises a `confirmation` card of
//! `source: "plugin"` in that conversation whatever the approval level, the conversation needs
//! the person while it waits, and only the person's answer reaches the plugin; a
//! `typeToConfirm` card takes **Confirm** only with the text typed; a Stop closes the card and
//! answers the plugin `declined` / `stopped`.

use super::{World, both, world};
use crate::card::{Card, CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmDecision, ConfirmSource};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::RunId;
use crate::plugin::confirm_ask::{
    CANCELLED, ConfirmAskAnswer, ConfirmAskDecision, ConfirmAskParams, PluginConfirmAsk,
};
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::names::PluginId;
use crate::provider::ToolSpec;
use serde_json::{Value, json};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::Poll;

type Answers = Arc<Mutex<Vec<ConfirmAskAnswer>>>;

/// A world whose plugin `demo` offers `deploy`, which asks the person `params` during each
/// call, under the approval mode `mode`.
fn asking_world(params: Value, mode: ApprovalMode) -> (World, Answers) {
    let w = world();
    block_on(w.engine.choose(
        &w.conv,
        &ChoicePatch {
            approval_mode: Some(mode),
            ..Default::default()
        },
    ))
    .unwrap();
    w.plugins.set_tools(vec![ToolSpec {
        name: "demo__deploy".into(),
        description: "Deploys.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    let answers = Answers::default();
    let params = ConfirmAskParams::parse(&params).unwrap();
    w.plugins
        .set_confirm_asking(w.engine.confirm_desk(), params, answers.clone());
    w.plugins.push(Ok(ToolOutcome {
        content: "deployed".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }));
    w.provider
        .push_tool_call("toolu_1", "demo__deploy", json!({}));
    w.provider.push_text("Done.");
    (w, answers)
}

fn deploy() -> Value {
    json!({ "action": "Deploy main to production", "target": "acme/site",
        "details": "Runs `deploy.yml` on `main`.", "warnings": ["Customers see it at once."] })
}

fn plugin_cards(w: &World) -> Vec<Card> {
    w.cards()
        .into_iter()
        .filter(
            |c| matches!(&c.body, CardBody::Confirmation(d) if d.source == ConfirmSource::Plugin),
        )
        .collect()
}

fn confirm(choice: ConfirmChoice, reason: Option<&str>, typed: Option<&str>) -> CardAnswer {
    CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: typed.map(str::to_owned),
        pick: None,
        options: None,
    }
}

/// **Confirm** pressing the choice `id` (`None`: no pick sent).
fn pick(id: Option<&str>) -> CardAnswer {
    CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: id.map(str::to_owned),
        options: None,
    }
}

/// What was seen while the card waited: the conversation's state, the turn's status, and
/// whether the plugin had been answered yet.
struct Seen {
    state: ConversationState,
    turn: TurnStatus,
    answered_before: bool,
}

/// Runs the turn of `text`; once the plugin's card shows, gives it each of `answers` in turn
/// (the results of all but the last are returned), then lets the turn end.
fn send_answering(
    w: &World,
    answers: &Answers,
    given: Vec<CardAnswer>,
) -> (RunId, Seen, Vec<Result<(), EngineError>>) {
    let run = block_on(w.engine.send(&w.conv, "Deploy it.")).unwrap();
    let mut seen = None;
    let mut results = Vec::new();
    {
        let mut turn = pin!(w.engine.drive(&run));
        let mut given = given.into_iter();
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done);
            }
            let card = plugin_cards(w)
                .into_iter()
                .find(|c| c.status == Some(CardStatus::Pending));
            if let Some(card) = card {
                seen.get_or_insert_with(|| Seen {
                    state: w.conversation().state,
                    turn: w.turn(&run).status,
                    answered_before: !answers.lock().unwrap().is_empty(),
                });
                if let Some(answer) = given.next() {
                    let result = block_on(w.engine.answer_card(&card.id, &answer));
                    results.push(result.map(|resumed| assert_eq!(resumed, None)));
                    cx.waker().wake_by_ref();
                }
            }
            Poll::Pending
        }))
        .unwrap();
    }
    (run, seen.expect("the card was shown"), results)
}

#[test]
fn a_confirmed_card_is_the_plugins_answer_and_the_call_goes_on() {
    let (w, answers) = asking_world(deploy(), ApprovalMode::ImportantOnly);
    let given = vec![confirm(ConfirmChoice::Confirm, Some("ignored"), None)];
    let (run, seen, results) = send_answering(&w, &answers, given);
    assert!(results.iter().all(Result::is_ok), "{results:?}");
    assert_eq!(seen.state, ConversationState::NeedsYou, "needs the person");
    assert_eq!(seen.turn, TurnStatus::Running, "its call is still open");
    assert!(!seen.answered_before, "the plugin waited for the person");
    let got = answers.lock().unwrap().clone();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].decision, ConfirmAskDecision::Confirmed);
    assert_eq!(got[0].reason, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);

    let cards = plugin_cards(&w);
    assert_eq!(cards.len(), 1);
    let card = &cards[0];
    assert_eq!(card.status, Some(CardStatus::Answered));
    assert_eq!(
        card.tool_call_id.as_ref().map(|c| c.0.as_str()),
        Some("toolu_1")
    );
    assert!(
        card.fallback.contains("Deploy main to production"),
        "{}",
        card.fallback
    );
    let CardBody::Confirmation(data) = &card.body else {
        unreachable!()
    };
    let plugin = data.plugin.as_ref().unwrap();
    assert_eq!(plugin.id, "demo");
    assert_eq!(data.target.as_deref(), Some("acme/site"));
    assert_eq!(data.warnings, ["Customers see it at once."]);
    assert!(matches!(&card.outcome,
        Some(CardOutcome::Confirmation(o)) if o.decision == ConfirmDecision::Confirmed));
}

#[test]
fn a_declined_card_tells_the_plugin_why() {
    let (w, answers) = asking_world(deploy(), ApprovalMode::ImportantOnly);
    let given = vec![confirm(
        ConfirmChoice::Decline,
        Some(" Not on a Friday. "),
        None,
    )];
    let (run, _, results) = send_answering(&w, &answers, given);
    assert!(results.iter().all(Result::is_ok), "{results:?}");
    assert_eq!(
        *answers.lock().unwrap(),
        [ConfirmAskAnswer::declined("Not on a Friday.")]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(plugin_cards(&w)[0].status, Some(CardStatus::Declined));
}

#[test]
fn every_approval_level_shows_the_card_never_ask_included() {
    for mode in [
        ApprovalMode::Never,
        ApprovalMode::ImportantOnly,
        ApprovalMode::AskLarge,
        ApprovalMode::AskEvery,
    ] {
        let (w, answers) = asking_world(deploy(), mode.clone());
        let given = vec![confirm(ConfirmChoice::Confirm, None, None)];
        let (_, seen, _) = send_answering(&w, &answers, given);
        assert!(
            !seen.answered_before,
            "{mode:?}: nobody but the person answered"
        );
        assert_eq!(plugin_cards(&w).len(), 1, "{mode:?}");
        assert_eq!(answers.lock().unwrap().len(), 1, "{mode:?}");
    }
}

#[test]
fn type_to_confirm_takes_confirm_only_with_the_text_typed_exactly() {
    let mut params = deploy();
    params["typeToConfirm"] = json!("production");
    let (w, answers) = asking_world(params, ApprovalMode::ImportantOnly);
    let given = vec![
        confirm(ConfirmChoice::Confirm, None, None),
        confirm(ConfirmChoice::Confirm, None, Some("Production")),
        confirm(ConfirmChoice::AlwaysAllow, None, Some("production")),
        confirm(ConfirmChoice::Confirm, None, Some("production")),
    ];
    let (_, _, results) = send_answering(&w, &answers, given);
    assert_eq!(results.len(), 4);
    for refused in &results[..3] {
        assert!(
            matches!(refused, Err(EngineError::Invalid(_))),
            "{refused:?}"
        );
    }
    assert!(results[3].is_ok(), "{:?}", results[3]);
    assert_eq!(
        answers.lock().unwrap()[0].decision,
        ConfirmAskDecision::Confirmed
    );
    let card = &plugin_cards(&w)[0];
    let CardBody::Confirmation(data) = &card.body else {
        unreachable!()
    };
    assert_eq!(data.type_to_confirm.as_deref(), Some("production"));
}

#[test]
fn stop_closes_the_card_and_answers_the_plugin_stopped() {
    let (w, answers) = asking_world(deploy(), ApprovalMode::ImportantOnly);
    let run = block_on(w.engine.send(&w.conv, "Deploy it.")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), w.engine.stop(&w.conv));
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    // The fake's wait is part of the call the stop dropped, so it notes nothing; the host's
    // request outlives the call and reads `declined` / `stopped` (`call_desk`'s tests, the
    // host's `native_confirm`). What matters here: no answer was made up.
    assert!(answers.lock().unwrap().is_empty());
    let cards = plugin_cards(&w);
    assert_eq!(cards.len(), 1, "the card was shown before the stop");
    assert_eq!(cards[0].status, Some(CardStatus::Expired));
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    assert!(w.engine.permits().confirms.is_empty());
}

#[test]
fn a_card_left_by_a_restart_expires() {
    let (w, answers) = asking_world(deploy(), ApprovalMode::ImportantOnly);
    let run = block_on(w.engine.send(&w.conv, "Deploy it.")).unwrap();
    {
        // Driven until the card shows, then dropped as a crash leaves it.
        let mut turn = pin!(w.engine.drive(&run));
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done.map(|_| ()));
            }
            if plugin_cards(&w).is_empty() {
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            Poll::Ready(Ok(()))
        }))
        .unwrap();
    }
    assert!(answers.lock().unwrap().is_empty());
    block_on(w.restarted().recover()).unwrap();
    assert_eq!(plugin_cards(&w)[0].status, Some(CardStatus::Expired));
    // An answer to it now is refused: nothing waits for it.
    let card = plugin_cards(&w).remove(0);
    let late = block_on(
        w.engine
            .answer_card(&card.id, &confirm(ConfirmChoice::Confirm, None, None)),
    );
    assert!(matches!(late, Err(EngineError::Conflict(_))), "{late:?}");
}

#[test]
fn nobody_is_asked_without_a_call_under_way() {
    let w = world();
    let ask = PluginConfirmAsk {
        workspace: w.slug.clone(),
        plugin: PluginId::parse("demo").unwrap(),
        plugin_name: "Demo".into(),
        conversation: w.conv.clone(),
        params: ConfirmAskParams::parse(&deploy()).unwrap(),
    };
    assert!(w.engine.confirm_desk().ask(ask).is_err());
}

fn finish() -> Value {
    json!({ "action": "Finish the worktree", "details": "3 commits ahead of `main`.",
        "choices": [
            { "id": "push", "title": "End and push to a branch", "icon": "upload" },
            { "id": "discard", "title": "End and discard", "danger": true },
        ] })
}

/// **Confirm** pressing `pick` with the dialog's `options`.
fn pick_with(pick: Option<&str>, options: Value) -> CardAnswer {
    CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: pick.map(str::to_owned),
        options: Some(options),
    }
}

#[test]
fn a_card_with_choices_takes_a_pick_it_lists_with_the_dialogs_options() {
    let (w, answers) = asking_world(finish(), ApprovalMode::ImportantOnly);
    let given = vec![
        pick(None),
        pick(Some("merge")),
        confirm(ConfirmChoice::AlwaysAllow, None, None),
        pick_with(Some("push"), json!({ "remote": 3 })),
        pick_with(Some("push"), json!({ "remote": "origin" })),
    ];
    let (run, _, results) = send_answering(&w, &answers, given);
    assert_eq!(results.len(), 5);
    for refused in &results[..4] {
        assert!(
            matches!(refused, Err(EngineError::Invalid(_))),
            "{refused:?}"
        );
    }
    assert!(results[4].is_ok(), "{:?}", results[4]);
    let got = answers.lock().unwrap().clone();
    assert_eq!(
        serde_json::to_value(&got).unwrap(),
        json!([{ "decision": "confirmed", "choice": "push", "options": { "remote": "origin" } }])
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let card = &plugin_cards(&w)[0];
    let CardBody::Confirmation(data) = &card.body else {
        unreachable!()
    };
    let ids: Vec<&str> = data.choices.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["push", "discard"]);
    assert!(data.choices[1].danger);
    assert_eq!(card.status, Some(CardStatus::Answered));
    assert!(matches!(&card.outcome,
        Some(CardOutcome::Confirmation(o)) if o.pick.as_deref() == Some("push")));
}

#[test]
fn cancel_on_a_card_with_choices_answers_the_reason() {
    let (w, answers) = asking_world(finish(), ApprovalMode::ImportantOnly);
    let mut cancel = confirm(ConfirmChoice::Decline, Some(CANCELLED), None);
    if let CardAnswer::Confirmation { pick, .. } = &mut cancel {
        // Ignored on Cancel.
        *pick = Some("push".into());
    }
    let (_, _, results) = send_answering(&w, &answers, vec![cancel]);
    assert!(results.iter().all(Result::is_ok), "{results:?}");
    assert_eq!(
        *answers.lock().unwrap(),
        [ConfirmAskAnswer::declined(CANCELLED)]
    );
    let card = &plugin_cards(&w)[0];
    assert_eq!(card.status, Some(CardStatus::Declined));
    assert!(matches!(&card.outcome, Some(CardOutcome::Confirmation(o)) if o.pick.is_none()));
}

#[test]
fn a_pick_or_options_on_a_card_without_choices_are_refused() {
    let (w, answers) = asking_world(deploy(), ApprovalMode::ImportantOnly);
    let mut options_alone = confirm(ConfirmChoice::Confirm, None, None);
    if let CardAnswer::Confirmation { options, .. } = &mut options_alone {
        *options = Some(json!({ "remote": "origin" }));
    }
    let given = vec![
        pick(Some("push")),
        options_alone,
        confirm(ConfirmChoice::Confirm, None, None),
    ];
    let (_, _, results) = send_answering(&w, &answers, given);
    assert!(
        matches!(results[0], Err(EngineError::Invalid(_))),
        "{results:?}"
    );
    assert!(
        matches!(results[1], Err(EngineError::Invalid(_))),
        "{results:?}"
    );
    assert!(results[2].is_ok(), "{results:?}");
    assert_eq!(answers.lock().unwrap()[0], {
        let mut a = ConfirmAskAnswer::declined("x");
        a.decision = ConfirmAskDecision::Confirmed;
        a.reason = None;
        a
    });
}

#[allow(dead_code)]
fn _futures_are_send<F: Future>(_: F) {}
