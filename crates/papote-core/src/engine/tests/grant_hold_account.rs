//! A runner asks for an account its grant lacks during a tool call (design: Connected accounts ›
//! 5.3, 5.4): judged at the size of the scopes the manifest declares, the account card raised by
//! the plugin when the level asks, **Confirm** granting the account with exactly those scopes,
//! **Decline** refusing; an account of a provider the manifest does not request is refused with
//! no card.

use super::{World, shipped, world};
use crate::card::{Card, CardAnswer, CardBody, CardStatus};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{Act, Item};
use crate::plugin::PluginHost;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::grant_desk::GrantAnswer;
use crate::plugin::manifest::parse;
use crate::plugin::mcp::ToolOutcome;
use crate::provider::ToolSpec;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::json;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::Poll;

type Answers = Arc<Mutex<Vec<GrantAnswer>>>;

const ME: &str = "account:google/me@gmail.com";

/// `mail`, requesting `account:google` with `gmail.readonly`, added with nothing granted; its
/// `fetch` asks for `act` during each call, under `mode`.
fn asking_world(act: &str, mode: ApprovalMode) -> (World, Answers) {
    asking_with(act, mode, "gmail.readonly")
}

/// As [`asking_world`], the manifest declaring `scope`.
fn asking_with(act: &str, mode: ApprovalMode, scope: &str) -> (World, Answers) {
    asking_on(world(), act, mode, scope)
}

/// As [`asking_with`], over `w`.
fn asking_on(w: World, act: &str, mode: ApprovalMode, scope: &str) -> (World, Answers) {
    block_on(w.engine.choose(
        &w.conv,
        &ChoicePatch {
            approval_mode: Some(mode),
            ..Default::default()
        },
    ))
    .unwrap();
    let manifest = parse(
        &json!({ "id": "mail", "name": "Mail", "version": "1.0.0", "api": 1,
            "permissions": [{ "item": "account:google", "scopes": [scope],
                              "why": "Reads your mail" }] })
        .to_string(),
    )
    .unwrap();
    let grant = PluginGrant::of(&manifest, Timestamp(0));
    w.plugins.set_found(Found {
        valid: vec![manifest],
        refused: Default::default(),
    });
    block_on(w.store.set_added_plugins(&w.slug, vec![grant.clone()])).unwrap();
    w.plugins.set_added(&w.slug, vec![grant]);
    w.plugins.set_tools(vec![ToolSpec {
        name: "mail__fetch".into(),
        description: "Fetches.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    let answers = Answers::default();
    w.plugins.set_grant_asking(
        w.engine.grant_desk(),
        Act::parse(act).unwrap(),
        answers.clone(),
    );
    w.plugins.push(Ok(ToolOutcome {
        content: "fetched".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }));
    w.provider
        .push_tool_call("toolu_1", "mail__fetch", json!({}));
    w.provider.push_text("Done.");
    (w, answers)
}

fn account_cards(w: &World) -> Vec<Card> {
    w.cards()
        .into_iter()
        .filter(
            |c| matches!(&c.body, CardBody::Confirmation(d) if d.source == ConfirmSource::Plugin),
        )
        .collect()
}

/// Runs a turn, answering the first account card with `choice` while the call waits for it.
fn send_answering(w: &World, choice: Option<ConfirmChoice>) -> crate::ids::RunId {
    let run = block_on(w.engine.send(&w.conv, "Read my mail.")).unwrap();
    let mut answered = choice.is_none();
    {
        let mut turn = pin!(w.engine.drive(&run));
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done);
            }
            if !answered && let Some(card) = account_cards(w).into_iter().next() {
                answered = true;
                let answer = CardAnswer::Confirmation {
                    choice: choice.unwrap_or(ConfirmChoice::Decline),
                    reason: None,
                    typed: None,
                    pick: None,
                    options: None,
                };
                block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
                cx.waker().wake_by_ref();
            }
            Poll::Pending
        }))
        .unwrap();
    }
    run
}

fn stored(w: &World) -> PluginGrant {
    block_on(w.store.added_plugins(&w.slug)).unwrap().remove(0)
}

/// Reading mail is large: Only most important, which asks before no small one, shows the card.
#[test]
fn the_account_card_grants_the_account_with_the_declared_scopes() {
    let (w, answers) = asking_on(shipped(), ME, ApprovalMode::ImportantOnly, "gmail.readonly");
    let run = send_answering(&w, Some(ConfirmChoice::Confirm));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(*answers.lock().unwrap(), [GrantAnswer::Granted]);
    let me = Item::parse(ME).unwrap();
    assert_eq!(stored(&w).account_scopes(&me), ["gmail.readonly"]);
    let cards = account_cards(&w);
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].status, Some(CardStatus::Answered));
    let CardBody::Confirmation(data) = &cards[0].body else {
        unreachable!()
    };
    // The catalogue's words, the plugin's own reason, the only hosts it reaches.
    assert!(
        data.details.contains("read your email"),
        "the scope's words"
    );
    assert!(
        data.details.contains("Reads your mail"),
        "the plugin's reason"
    );
    assert!(
        data.details.contains("gmail.googleapis.com"),
        "the host it reaches"
    );
    assert_eq!(data.plugin.as_ref().map(|p| p.name.as_str()), Some("Mail"));
    // Marked, so the shell does not call the whole card the plugin's words.
    assert!(data.account_card);
}

#[test]
fn declining_the_card_refuses_and_grants_nothing() {
    let (w, answers) = asking_on(shipped(), ME, ApprovalMode::ImportantOnly, "gmail.readonly");
    send_answering(&w, Some(ConfirmChoice::Decline));
    assert!(
        matches!(&answers.lock().unwrap()[..], [GrantAnswer::Refused(m)] if m.contains("declined"))
    );
    assert!(stored(&w).account_grants().is_empty());
    assert_eq!(account_cards(&w)[0].status, Some(CardStatus::Declined));
}

/// Never ask never asks: reading mail, large, is granted at once with no card.
#[test]
fn never_ask_grants_a_large_account_at_once() {
    let (w, answers) = asking_world(ME, ApprovalMode::Never);
    let run = send_answering(&w, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(account_cards(&w).is_empty());
    assert_eq!(*answers.lock().unwrap(), [GrantAnswer::Granted]);
    let me = Item::parse(ME).unwrap();
    assert_eq!(stored(&w).account_scopes(&me), ["gmail.readonly"]);
}

#[test]
fn a_level_that_allows_grants_at_once_and_another_provider_is_refused_without_a_card() {
    let (w, answers) = asking_with(ME, ApprovalMode::Never, "email");
    send_answering(&w, None);
    assert_eq!(*answers.lock().unwrap(), [GrantAnswer::Granted]);
    assert_eq!(stored(&w).account_grants().len(), 1);
    assert!(account_cards(&w).is_empty());

    let (w, answers) = asking_world("account:microsoft/me@x.com", ApprovalMode::Never);
    send_answering(&w, None);
    assert!(
        matches!(&answers.lock().unwrap()[..], [GrantAnswer::Refused(m)] if m.contains("does not request")),
        "{:?}",
        answers.lock().unwrap()
    );
    assert!(stored(&w).account_grants().is_empty());
}
