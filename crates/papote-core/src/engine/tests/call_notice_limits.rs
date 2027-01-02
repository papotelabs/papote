//! The edges of the notices of started conversations ([`crate::engine::child_notice`]): where a
//! notice waits instead of waking, what is told once, what is never told, how the child's text
//! is shown, and the wait of `papote.send_message`.

use super::call_notice::{notices, started_child};
use super::call_start::{Starter, conv_of, start_call, started, world, world_with};
use super::confirm_notify::result_of;
use super::send_message::{messages_of, send_to, text_of};
use super::{World, both};
use crate::approval_levels::MemoryLevels;
use crate::conversation::ConversationState;
use crate::engine::child_notes::WAKES_PER_CHILD;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::message::MessageStatus;
use crate::store::{ChangeSet, Store};
use crate::time::{Sleep, Timer};
use serde_json::json;
use std::future::poll_fn;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

/// The notices waiting queued in the conversation of the world.
fn queued_notices(w: &World) -> usize {
    messages_of(w, &w.conv)
        .iter()
        .filter(|m| {
            m.status == MessageStatus::Queued && text_of(m).contains("a notice from Papote")
        })
        .count()
}

/// Drives the child's first turn to its end ("Docs built.").
fn end_child(w: &World, starter: &Starter) {
    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();
}

#[test]
fn a_notice_queued_in_a_parent_whose_turn_ended_starts_its_next_turn() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    // A notice queued in the turn that has just ended, which no loop drives any more.
    let parent = conv_of(&w, &w.conv);
    let last = block_on(w.store.turns(&w.conv)).unwrap().pop().unwrap().id;
    let queued = block_on(w.engine.queue_message(&parent, &last, "a notice", &[])).unwrap();

    block_on(
        w.engine
            .continue_queued(&w.conv, &queued, &child, None, starter.as_ref()),
    );

    let turns = starter.turns();
    assert_eq!(turns.len(), 2, "the parent's next turn was handed over");
    assert_eq!(w.turn(&turns[1]).conversation_id, w.conv);
    assert_eq!(conv_of(&w, &w.conv).state, ConversationState::Working);
    assert!(
        messages_of(&w, &w.conv)
            .iter()
            .all(|m| m.status != MessageStatus::Queued),
        "it was read by the turn"
    );
}

#[test]
fn the_notices_of_one_child_wake_the_parent_a_bounded_number_of_times() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    let max = usize::try_from(WAKES_PER_CHILD).unwrap();
    let extra = 3;
    let mut woken = 0;
    for n in 0..max + extra {
        w.provider.push_text("Child says.");
        let turn = if n == 0 {
            starter.turns()[0].clone()
        } else {
            block_on(w.engine.send(&child, "More.")).unwrap()
        };
        block_on(w.engine.drive(&turn)).unwrap();
        for wake in starter.take_from(1) {
            woken += 1;
            w.provider.push_text("Noted.");
            block_on(w.engine.drive(&wake)).unwrap();
        }
    }

    assert_eq!(woken, max);
    assert_eq!(notices(&w, &w.conv).len(), max + extra);
    assert_eq!(queued_notices(&w), extra, "the others wait queued");
}

#[test]
fn recovery_at_startup_wakes_no_parent() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);

    // The child's turn was running when Papote stopped.
    assert_eq!(block_on(w.engine.recover()).unwrap(), 1);

    assert_eq!(conv_of(&w, &child).state, ConversationState::Interrupted);
    assert!(notices(&w, &w.conv).is_empty());
    assert_eq!(starter.turns().len(), 1);
}

#[test]
fn a_parent_another_action_holds_gets_the_notice_queued_with_no_nap() {
    let (w, starter) = world("assistant", "never");
    started_child(&w);

    let held = w.engine.hold(&w.conv).unwrap();
    end_child(&w, &starter);
    drop(held);

    assert_eq!(starter.turns().len(), 1, "no turn: the parent was busy");
    assert_eq!(starter.naps(), 0);
    assert_eq!(queued_notices(&w), 1, "kept for its next turn");
}

#[test]
fn one_change_saved_twice_is_told_once() {
    let (w, _) = world("assistant", "never");
    let child = started_child(&w);
    let mut ended = conv_of(&w, &child);
    ended.state = ConversationState::YourTurn;

    let first = block_on(w.engine.state_changes(std::slice::from_ref(&ended), &[]));
    let second = block_on(w.engine.state_changes(std::slice::from_ref(&ended), &[]));

    assert_eq!((first.tell.len(), second.tell.len()), (1, 0));
}

#[test]
fn marking_a_child_done_or_reopening_it_tells_nothing() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    let mut done = conv_of(&w, &child);
    done.state = ConversationState::Done;
    assert!(
        block_on(w.engine.state_changes(&[done], &[]))
            .tell
            .is_empty()
    );

    let mut ended = conv_of(&w, &child);
    ended.state = ConversationState::Ended;
    block_on(w.store.commit(ChangeSet {
        conversations: vec![ended],
        ..Default::default()
    }))
    .unwrap();
    let mut reopened = conv_of(&w, &child);
    reopened.state = ConversationState::YourTurn;
    assert!(
        block_on(w.engine.state_changes(&[reopened], &[]))
            .tell
            .is_empty()
    );
    assert_eq!(notices(&w, &w.conv).len(), 1, "only the end of its turn");
}

#[test]
fn hidden_characters_of_the_childs_text_reach_the_parent_as_escapes() {
    let (w, starter) = world("assistant", "never");
    started_child(&w);
    w.provider.push_text("Docs \u{202E}built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();

    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice")
    };
    assert!(!text.contains('\u{202E}'), "{text}");
    assert!(text.contains("built."), "{text}");
}

/// A timer that never fires: it only has to exist for a wait to be allowed.
struct NeverTimer;

impl Timer for NeverTimer {
    fn sleep(&self, _: Duration) -> Sleep {
        Box::pin(std::future::pending())
    }
}

/// Ready once `ready` holds; meanwhile yields to the other future of [`both`].
async fn until(ready: impl Fn() -> bool) {
    poll_fn(|cx| {
        if ready() {
            Poll::Ready(())
        } else {
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await;
}

#[test]
fn a_message_that_waits_for_its_answer_is_not_told_again_when_the_turn_ends() {
    let (mut w, starter) = world_with(
        "boss",
        "never",
        Arc::new(MemoryLevels::default()),
        Starter::default(),
    );
    w.engine = w.engine.with_timer(Arc::new(NeverTimer));
    let child: ConversationId = {
        start_call(&w, "t1", "Build the docs.");
        w.provider.push_text("Started it.");
        w.send("Get the docs built in the background.");
        started(&w).pop().unwrap().id
    };
    end_child(&w, &starter);
    for wake in starter.take_from(1) {
        w.provider.push_text("Noted.");
        block_on(w.engine.drive(&wake)).unwrap();
    }
    assert_eq!(notices(&w, &w.conv).len(), 1, "the end of its first turn");

    let mut ask = send_to(&child);
    ask["wait"] = json!(true);
    w.provider.push_tool_call("s1", "papote__send_message", ask);
    w.provider.push_text("Index rebuilt.");
    w.provider.push_text("Got it.");
    let run = block_on(w.engine.send(&w.conv, "Ask it to rebuild the index.")).unwrap();
    let (sender, there) = both(w.engine.drive(&run), async {
        until(|| starter.turns().len() > 1).await;
        let turn = starter.turns()[1].clone();
        w.engine.drive(&turn).await
    });
    sender.unwrap();
    there.unwrap();

    let (text, is_error) = result_of(&w, "s1");
    assert!(!is_error && text.contains("Index rebuilt."), "{text}");
    assert_eq!(notices(&w, &w.conv).len(), 1, "the answer told it already");
    assert_eq!(starter.turns().len(), 2, "no wake of the parent");
}
