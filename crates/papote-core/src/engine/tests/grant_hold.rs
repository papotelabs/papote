//! A plugin's access that its permissions do not list, held during a tool call while the agent's
//! approval level answers (wiki: Permissions and approval levels › 5, step ③): the runner's
//! question reaches the turn, which raises one card; the person's answer settles the held
//! access, adds to Granted or Blocked, and the tool never sees a refusal that was not theirs.

use super::{World, shipped, world};
use crate::card::{Card, CardAnswer, CardBody, CardOutcome};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{Act, Decision, Item};
use crate::plugin::added::PluginGrant;
use crate::plugin::grant_desk::GrantAnswer;
use crate::plugin::manifest::BackendKind;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::Permissions;
use crate::plugin::refused::{PermissionChoice, RefusedChoice};
use crate::provider::ToolSpec;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::json;
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::Poll;

type Answers = Arc<Mutex<Vec<GrantAnswer>>>;

/// A world whose plugin `demo` is added with nothing granted, offers `fetch`, and asks to reach
/// `act` during each call, under the approval mode `mode`.
fn asking_world(act: &str, mode: ApprovalMode) -> (World, Answers) {
    asking_on(world(), act, mode)
}

/// As [`asking_world`], over `w`.
fn asking_on(w: World, act: &str, mode: ApprovalMode) -> (World, Answers) {
    block_on(w.engine.choose(
        &w.conv,
        &ChoicePatch {
            approval_mode: Some(mode),
            ..Default::default()
        },
    ))
    .unwrap();
    w.plugins.set_tools(vec![ToolSpec {
        name: "demo__fetch".into(),
        description: "Fetches.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    let grant = PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions::default(),
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    };
    block_on(w.store.set_added_plugins(&w.slug, vec![grant])).unwrap();
    let answers = Answers::default();
    w.plugins.set_grant_asking(
        w.engine.grant_desk(),
        Act::parse(act).unwrap(),
        answers.clone(),
    );
    (w, answers)
}

fn ok() -> ToolOutcome {
    ToolOutcome {
        content: "fetched".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

fn refusal_cards(w: &World) -> Vec<Card> {
    w.cards()
        .into_iter()
        .filter(|c| matches!(c.body, CardBody::PermissionRefused(_)))
        .collect()
}

/// Runs the turn of `text`, answering the first card it raises with `choice` while the plugin's
/// call waits for it. Returns the turn's run.
fn send_answering(w: &World, text: &str, choice: PermissionChoice) -> crate::ids::RunId {
    let run = block_on(w.engine.send(&w.conv, text)).unwrap();
    let mut answered = false;
    {
        let mut turn = pin!(w.engine.drive(&run));
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done);
            }
            if !answered && let Some(card) = refusal_cards(w).into_iter().next() {
                answered = true;
                let answer = CardAnswer::PermissionRefused { choice };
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

fn act(text: &str) -> Act {
    Act::parse(text).unwrap()
}

fn script(w: &World) {
    w.plugins.push(Ok(ok()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Done.");
}

#[test]
fn add_and_continue_grants_the_item_and_the_access_goes_on() {
    let (w, answers) = asking_world("network:https://quay.io", ApprovalMode::ImportantOnly);
    script(&w);
    let run = send_answering(&w, "Pull it.", PermissionChoice::AlwaysAllow);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(*answers.lock().unwrap(), [GrantAnswer::Granted]);
    let grant = stored(&w);
    assert_eq!(grant.permissions.network, ["https://quay.io"]);
    assert_eq!(
        grant.decide(&act("network:https://quay.io")),
        Decision::Granted
    );
    assert_eq!(w.plugins.added(&w.slug)[0], grant, "the host was told");
    let cards = refusal_cards(&w);
    assert_eq!(cards.len(), 1, "one card, and none after the call");
    let CardBody::PermissionRefused(data) = &cards[0].body else {
        unreachable!()
    };
    assert_eq!(data.refusal.target, "https://quay.io");
    assert!(data.waiting, "the call waits for this card");
    assert_eq!(data.tool.as_deref(), Some("demo.fetch"));
    assert!(matches!(
        &cards[0].outcome,
        Some(CardOutcome::PermissionRefused(o)) if o.choice == RefusedChoice::AllowedAlways
    ));
}

#[test]
fn only_this_time_lends_it_and_writes_nothing() {
    let (w, answers) = asking_world("network:https://quay.io", ApprovalMode::ImportantOnly);
    script(&w);
    send_answering(&w, "Pull it.", PermissionChoice::AllowOnce);
    assert_eq!(*answers.lock().unwrap(), [GrantAnswer::Granted]);
    assert!(stored(&w).permissions.network.is_empty());
    let (_, plugin, lent) = w.plugins.lent().into_iter().next().unwrap();
    assert_eq!(plugin.as_str(), "demo");
    assert_eq!(lent.network, ["https://quay.io"]);
}

#[test]
fn decline_refuses_the_access_and_writes_nothing() {
    let (w, answers) = asking_world("network:https://quay.io", ApprovalMode::ImportantOnly);
    script(&w);
    let run = send_answering(&w, "Pull it.", PermissionChoice::KeepRefused);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let answers = answers.lock().unwrap();
    assert!(matches!(&answers[..], [GrantAnswer::Refused(m)] if m.contains("declined")));
    let grant = stored(&w);
    assert_eq!(
        grant.decide(&act("network:https://quay.io")),
        Decision::NotListed
    );
    assert!(grant.blocked_items().is_empty());
}

#[test]
fn never_blocks_the_item_and_refuses_the_access() {
    let (w, answers) = asking_world("program:docker", ApprovalMode::ImportantOnly);
    script(&w);
    send_answering(&w, "Run it.", PermissionChoice::Never);
    let answers = answers.lock().unwrap();
    assert!(matches!(&answers[..], [GrantAnswer::Refused(m)] if m.contains("blocked")));
    let grant = stored(&w);
    assert_eq!(
        grant.blocked_items(),
        [Item::parse("program:docker").unwrap()]
    );
    assert_eq!(grant.decide(&act("program:docker")), Decision::Blocked);
    assert!(matches!(
        &refusal_cards(&w)[0].outcome,
        Some(CardOutcome::PermissionRefused(o)) if o.choice == RefusedChoice::Blocked
    ));
}

#[test]
fn every_approval_mode_but_never_ask_asks_before_adding_a_permission() {
    for mode in [
        ApprovalMode::AskEvery,
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
    ] {
        let (w, answers) = asking_world("network:https://quay.io", mode.clone());
        script(&w);
        send_answering(&w, "Pull it.", PermissionChoice::KeepRefused);
        assert_eq!(refusal_cards(&w).len(), 1, "{mode:?}");
        assert_eq!(answers.lock().unwrap().len(), 1, "{mode:?}");
    }
}

#[test]
fn never_ask_adds_a_small_and_a_large_permission_at_once() {
    for act in ["network:https://quay.io", "program:bash"] {
        let (w, answers) = asking_world(act, ApprovalMode::Never);
        script(&w);
        send_answering(&w, "Pull it.", PermissionChoice::KeepRefused);
        assert!(refusal_cards(&w).is_empty(), "{act}");
        assert_eq!(*answers.lock().unwrap(), [GrantAnswer::Granted], "{act}");
        assert_eq!(stored(&w).granted_items(), [Item::parse(act).unwrap()]);
    }
}

#[test]
fn only_most_important_adds_a_small_permission_at_once_and_asks_for_a_large_one() {
    let (w, answers) = asking_on(
        shipped(),
        "network:https://quay.io",
        ApprovalMode::ImportantOnly,
    );
    // Declared by the manifest, the host is small; one it never declared is large (below).
    super::permission_tools::declare_network(&w, "demo", &["https://quay.io"]);
    script(&w);
    send_answering(&w, "Pull it.", PermissionChoice::KeepRefused);
    assert!(refusal_cards(&w).is_empty());
    assert_eq!(*answers.lock().unwrap(), [GrantAnswer::Granted]);
    assert_eq!(
        stored(&w).granted_items(),
        [Item::parse("network:https://quay.io").unwrap()]
    );

    // The locked row: a large item asks the person at every level that asks at all.
    let (w, answers) = asking_on(shipped(), "program:bash", ApprovalMode::ImportantOnly);
    script(&w);
    send_answering(&w, "Pull it.", PermissionChoice::KeepRefused);
    assert_eq!(refusal_cards(&w).len(), 1);
    assert_eq!(answers.lock().unwrap().len(), 1);
    assert!(stored(&w).granted_items().is_empty());

    // A host the manifest never declared is large too.
    let (w, answers) = asking_on(
        shipped(),
        "network:https://quay.io",
        ApprovalMode::ImportantOnly,
    );
    script(&w);
    send_answering(&w, "Pull it.", PermissionChoice::KeepRefused);
    assert_eq!(refusal_cards(&w).len(), 1);
    assert_eq!(answers.lock().unwrap().len(), 1);
    assert!(stored(&w).granted_items().is_empty());
}

#[test]
fn a_question_still_held_when_its_call_ends_is_dropped_with_it() {
    let (w, answers) = asking_world("network:https://quay.io", ApprovalMode::ImportantOnly);
    script(&w);
    let run = block_on(w.engine.send(&w.conv, "Pull it.")).unwrap();
    {
        // The turn is driven until the card holds the plugin's question, then dropped as a
        // stop drops it: the call ends with the card still pending.
        let mut turn = pin!(w.engine.drive(&run));
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done.map(|_| ()));
            }
            if refusal_cards(&w).is_empty() {
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            Poll::Ready(Ok(()))
        }))
        .unwrap();
        assert_eq!(w.engine.permits().waiting.len(), 1, "held on the card");
    }
    assert!(
        w.engine.permits().waiting.is_empty(),
        "dropped with its call"
    );
    assert!(answers.lock().unwrap().is_empty(), "no answer was made up");
}

#[test]
fn a_held_card_needs_the_person_until_it_is_answered() {
    use crate::conversation::ConversationState;
    let (w, _answers) = asking_world("network:https://quay.io", ApprovalMode::ImportantOnly);
    script(&w);
    let run = block_on(w.engine.send(&w.conv, "Pull it.")).unwrap();
    let mut pending = None;
    let mut after_answer = None;
    {
        let mut turn = pin!(w.engine.drive(&run));
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done);
            }
            if pending.is_none()
                && let Some(card) = refusal_cards(&w).into_iter().next()
            {
                pending = Some(w.conversation().state);
                let answer = CardAnswer::PermissionRefused {
                    choice: PermissionChoice::KeepRefused,
                };
                block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
                after_answer = Some(w.conversation().state);
            }
            cx.waker().wake_by_ref();
            Poll::Pending
        }))
        .unwrap();
    }
    assert_eq!(pending, Some(ConversationState::NeedsYou));
    assert_eq!(after_answer, Some(ConversationState::Working));
}

#[test]
fn the_conversation_needs_the_person_until_the_last_pending_card_is_settled() {
    use crate::card::CardStatus;
    use crate::conversation::ConversationState;
    use crate::ids::CardId;
    let (w, _answers) = asking_world("network:https://quay.io", ApprovalMode::ImportantOnly);
    script(&w);
    let run = block_on(w.engine.send(&w.conv, "Pull it.")).unwrap();
    let mut second = None;
    let mut after_first = None;
    let mut after_second = None;
    {
        let mut turn = pin!(w.engine.drive(&run));
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done);
            }
            if second.is_none()
                && let Some(card) = refusal_cards(&w).into_iter().next()
            {
                // A second card the person must answer, pending beside the held one.
                let mut other = card.clone();
                other.id = CardId::generate(w.engine.ports.ids.as_ref());
                block_on(w.engine.save_card(&other)).unwrap();
                second = Some(other);
                let answer = CardAnswer::PermissionRefused {
                    choice: PermissionChoice::KeepRefused,
                };
                block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
                after_first = Some(w.conversation().state);
                let mut other = second.clone().expect("just saved");
                other.status = Some(CardStatus::Answered);
                block_on(w.engine.settle_plugin_cards(&w.conv, vec![other])).unwrap();
                after_second = Some(w.conversation().state);
            }
            cx.waker().wake_by_ref();
            Poll::Pending
        }))
        .unwrap();
    }
    assert_eq!(after_first, Some(ConversationState::NeedsYou));
    assert_eq!(after_second, Some(ConversationState::Working));
}

#[test]
fn nobody_is_asked_without_a_call_under_way() {
    let w = world();
    let ask = crate::plugin::grant_desk::GrantAsk {
        workspace: w.slug.clone(),
        plugin: PluginId::parse("demo").unwrap(),
        conversation: w.conv.clone(),
        act: act("network:https://quay.io"),
    };
    assert!(w.engine.grant_desk().ask(ask).is_err());
}

#[allow(dead_code)]
fn _futures_are_send<F: Future>(_: F) {}
