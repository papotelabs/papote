//! A conversation needs the person while a card of a turn in progress waits for them, whatever
//! raised the card and whatever the loop saves after it: a `permission-refused` card that
//! leaves the turn running keeps the conversation at needs-you (saved and published) through
//! the loop's next saves, rings the bell once, and goes back to working once answered.

use super::World;
use super::refused::{answer, failed, refusal_cards, refused, refusing_world};
use crate::card::CardStatus;
use crate::conversation::{ConversationState, Turn, TurnParent, TurnStatus};
use crate::fakes::{Script, block_on};
use crate::ids::{ConversationId, RunId, ToolCallId};
use crate::notification::NotificationKind;
use crate::path;
use crate::plugin::activity::ActivityInterface;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::refused::PermissionChoice;
use crate::provider::ProviderEvent;
use crate::time::Timestamp;
use crate::view::PatchOp;
use serde_json::json;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

fn fetched() -> ToolOutcome {
    ToolOutcome {
        content: "fetched".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

/// The states the conversation's header was published with on its own topic, in order.
fn published_states(w: &World) -> Vec<ConversationState> {
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, _)| *t == w.topic())
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } if path == path!["conversation"] => {
                serde_json::from_value(value["state"].clone()).ok()
            }
            _ => None,
        })
        .collect()
}

/// A turn whose first call is refused (its card stays pending, the turn goes on), whose second
/// call succeeds (the loop saves the conversation again), and whose model then keeps
/// answering: driven until that last answer, where `at_hang` looks and acts.
fn refused_then_running(at_hang: impl FnOnce(&World)) -> World {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/a",
    )]);
    w.plugins.push(Ok(failed()));
    w.plugins.push(Ok(fetched()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider
        .push_tool_call("toolu_2", "demo__fetch", json!({}));
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Still at it".into(),
        ))]));
    let run: RunId = block_on(w.engine.send(&w.conv, "Fetch it.")).unwrap();
    let mut at_hang = Some(at_hang);
    {
        let mut turn = pin!(w.engine.drive(&run));
        block_on(poll_fn(|cx| {
            if let Poll::Ready(done) = turn.as_mut().poll(cx) {
                return Poll::Ready(done);
            }
            if w.provider.requests().len() == 3
                && let Some(look) = at_hang.take()
            {
                look(&w);
                return Poll::Ready(Ok(()));
            }
            cx.waker().wake_by_ref();
            Poll::Pending
        }))
        .unwrap();
    }
    assert!(at_hang.is_none(), "the turn reached its last answer");
    w
}

#[test]
fn a_refused_card_left_pending_keeps_the_conversation_needing_the_person() {
    refused_then_running(|w| {
        let cards = refusal_cards(w);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].status, Some(CardStatus::Pending));
        // Saved: after the loop's saves of the second step and call.
        assert_eq!(w.conversation().state, ConversationState::NeedsYou);
        // Published: the last header the lists got says so too.
        let states = published_states(w);
        assert_eq!(
            states.last(),
            Some(&ConversationState::NeedsYou),
            "{states:?}"
        );
        // The bell: one needs-you entry, for that card.
        let bell: Vec<_> = w
            .sink
            .notifications()
            .into_iter()
            .filter(|n| n.kind == NotificationKind::NeedsYou)
            .collect();
        assert_eq!(bell.len(), 1, "{bell:?}");
        assert_eq!(bell[0].card.as_ref(), Some(&cards[0].id));
    });
}

#[test]
fn answering_the_last_pending_card_brings_the_conversation_back_to_working() {
    refused_then_running(|w| {
        let card = refusal_cards(w).remove(0);
        answer(w, &card, PermissionChoice::KeepRefused).unwrap();
        assert_eq!(w.conversation().state, ConversationState::Working);
        let states = published_states(w);
        assert_eq!(
            states.last(),
            Some(&ConversationState::Working),
            "{states:?}"
        );
    });
}

#[test]
fn a_refused_card_does_not_outlive_its_turn_as_needs_you() {
    let w = refusing_world();
    w.plugins.report_next(vec![refused(
        &w,
        ActivityInterface::Http,
        "https://h.org:443/a",
    )]);
    w.plugins.push(Ok(failed()));
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("I could not fetch it.");
    w.send("Fetch it.");
    // The turn is over: the person's turn, though the card may still be answered.
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    assert_eq!(refusal_cards(&w)[0].status, Some(CardStatus::Pending));
    // The next turn does not need the person for that old card.
    let before = published_states(&w).len();
    w.provider.push_text("Hello.");
    w.send("Hi.");
    let states = published_states(&w);
    assert!(
        !states[before..].contains(&ConversationState::NeedsYou),
        "{states:?}"
    );
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

/// Turn `n`'s id.
fn rid(n: u8) -> RunId {
    RunId::parse(&format!("r_{n:026}")).unwrap()
}

fn turn(n: u8, status: TurnStatus, parent: Option<u8>) -> Turn {
    Turn {
        id: rid(n),
        conversation_id: ConversationId::parse(&format!("c_{:026}", 1)).unwrap(),
        status,
        steps: 0,
        step_allowance: 0,
        cost_micros: 0,
        cost_allowance_micros: 0,
        plan_micros: None,
        plan_mark: None,
        interrupted: false,
        started_at: Timestamp(0),
        ended_at: None,
        parent: parent.map(|p| TurnParent {
            turn: rid(p),
            tool_call: ToolCallId("t1".into()),
            agent: "helper".into(),
            outside_session: None,
        }),
        handed_from: Vec::new(),
        unattended: false,
        pool: None,
    }
}

#[test]
fn a_card_holds_the_conversation_while_its_top_turn_is_in_progress() {
    use super::super::needs_you::{in_progress, turns_after};
    // A nested run (2) that completed, under a caller (1) still running: its card still waits.
    let turns = turns_after(
        vec![
            turn(1, TurnStatus::Running, None),
            turn(2, TurnStatus::Completed, Some(1)),
        ],
        &[],
    );
    assert!(in_progress(&turns, &rid(2)));
    assert!(in_progress(&turns, &rid(1)));
    // The caller ended (as the change being saved says): the card holds nothing.
    let ended = turns_after(
        turns.into_values().collect(),
        &[turn(1, TurnStatus::Completed, None)],
    );
    assert!(!in_progress(&ended, &rid(2)));
    // A waiting turn is in progress; an unknown one, or a parent loop, is not.
    let waiting = turns_after(vec![turn(3, TurnStatus::Waiting, None)], &[]);
    assert!(in_progress(&waiting, &rid(3)));
    assert!(!in_progress(&waiting, &rid(9)));
    let looped = turns_after(
        vec![
            turn(4, TurnStatus::Running, Some(5)),
            turn(5, TurnStatus::Running, Some(4)),
        ],
        &[],
    );
    assert!(!in_progress(&looped, &rid(4)));
}
