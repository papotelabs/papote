//! A parent's own acts on the conversation it started ([`crate::engine::child_notice`]): its
//! close and its stop are told to nobody, whenever the child's loop saves the stop, and cover
//! that one change only; a stop or close that failed, a stop the person raised first and a
//! child that closes itself are told as before.

use super::call_notice::{notices, started_child};
use super::call_start::{Starter, conv_of, start_call, started, world};
use super::confirm_notify::result_of;
use super::send_message::{messages_of, text_of};
use super::{World, both};
use crate::conversation::{ConversationState, TurnStatus};
use crate::fakes::{Script, block_on};
use crate::ids::ConversationId;
use crate::message::MessageStatus;
use serde_json::json;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::Poll;

/// The notices waiting queued in conversation `id`.
pub(super) fn queued_notices(w: &World, id: &ConversationId) -> Vec<String> {
    messages_of(w, id)
        .iter()
        .filter(|m| m.status == MessageStatus::Queued)
        .map(text_of)
        .filter(|t| t.contains("a notice from Papote"))
        .collect()
}

/// Polls `f` once: whether it is still pending.
pub(super) fn pending<F: Future>(mut f: Pin<&mut F>) -> bool {
    block_on(poll_fn(|cx| Poll::Ready(f.as_mut().poll(cx).is_pending())))
}

/// The started child's first turn ends ("Docs built."), and the parent's turn it woke is driven.
pub(super) fn end_child(w: &World, starter: &Starter) {
    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();
    for wake in starter.take_from(1) {
        w.provider.push_text("Noted.");
        block_on(w.engine.drive(&wake)).unwrap();
    }
}

/// The parent hears nothing: no notice told nor queued, no turn of it started.
fn nothing_told(w: &World, starter: &Starter, told_before: usize) {
    assert_eq!(
        notices(w, &w.conv).len(),
        told_before,
        "{:?}",
        notices(w, &w.conv)
    );
    assert!(queued_notices(w, &w.conv).is_empty());
    assert_eq!(starter.turns().len(), 1, "no turn of the parent started");
}

fn control(w: &World, call: &str, tool: &str, child: &ConversationId) {
    w.provider
        .push_tool_call(call, tool, json!({ "conversation": child.to_string() }));
}

#[test]
fn a_stop_of_a_turn_no_loop_drives_is_told_to_nobody_and_the_next_turn_end_is() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    control(&w, "x1", "papote__stop_conversation", &child);
    w.provider.push_text("Stopped it.");
    w.send("Stop the docs.");

    let (text, is_error) = result_of(&w, "x1");
    assert!(!is_error && text.starts_with("Stopped the turn"), "{text}");
    assert_eq!(w.turn(&starter.turns()[0]).status, TurnStatus::Stopped);
    nothing_told(&w, &starter, 0);

    // Its next turn, the person's, is told as usual.
    w.provider.push_text("Rebuilt.");
    let next = block_on(w.engine.send(&child, "Go on.")).unwrap();
    block_on(w.engine.drive(&next)).unwrap();
    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(text.contains("is now your-turn: its turn ended"), "{text}");
    assert_eq!(starter.turns().len(), 2, "it woke the parent");
}

#[test]
fn a_stop_of_a_driven_turn_is_told_to_nobody() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    let child_turn = starter.turns()[0].clone();
    // The child's model answers until stopped; the parent stops it meanwhile.
    w.provider.push(Script::Hang(Vec::new()));
    control(&w, "x1", "papote__stop_conversation", &child);
    w.provider.push_text("Stopped it.");

    let (driven, ()) = both(w.engine.drive(&child_turn), async {
        let run = w.engine.send(&w.conv, "Stop the docs.").await.unwrap();
        w.engine.drive(&run).await.unwrap();
    });
    driven.unwrap();

    let (text, is_error) = result_of(&w, "x1");
    assert!(!is_error && text.starts_with("Stopped the turn"), "{text}");
    assert_eq!(w.turn(&child_turn).status, TurnStatus::Stopped);
    nothing_told(&w, &starter, 0);
}

#[test]
fn a_stop_the_childs_loop_saves_after_the_parents_call_was_dropped_is_told_to_nobody() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    let child_turn = starter.turns()[0].clone();
    w.provider.push(Script::Hang(Vec::new()));
    let mut child_run = pin!(w.engine.drive(&child_turn));
    assert!(pending(child_run.as_mut()), "the model answers");

    // The parent's stop raises it, then its call is dropped (its turn is long over).
    {
        let mut stop = pin!(w.engine.stop_by(&child, Some(&w.conv)));
        assert!(pending(stop.as_mut()), "it waits on the child's loop");
    }
    block_on(child_run).unwrap();

    assert_eq!(w.turn(&child_turn).status, TurnStatus::Stopped);
    nothing_told(&w, &starter, 0);
}

#[test]
fn a_stop_the_person_raised_first_is_theirs_and_wakes_the_parent() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    let child_turn = starter.turns()[0].clone();
    w.provider.push(Script::Hang(Vec::new()));
    let mut child_run = pin!(w.engine.drive(&child_turn));
    assert!(pending(child_run.as_mut()));
    let mut theirs = pin!(w.engine.stop(&child));
    assert!(pending(theirs.as_mut()));
    let mut mine = pin!(w.engine.stop_by(&child, Some(&w.conv)));
    assert!(pending(mine.as_mut()));

    let (driven, (theirs, mine)) = both(child_run, async { (theirs.await, mine.await) });
    driven.unwrap();

    assert_eq!(theirs.unwrap(), Some(child_turn.clone()));
    assert_eq!(mine.unwrap(), None, "nothing left to stop");
    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(text.contains("its turn was stopped"), "{text}");
    assert_eq!(starter.turns().len(), 2, "it woke the parent");
}

#[test]
fn a_stop_whose_save_fails_leaves_the_next_stop_told() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);

    w.store.fail_commits(true);
    assert!(block_on(w.engine.stop_by(&child, Some(&w.conv))).is_err());
    w.store.fail_commits(false);
    // Nothing was stopped: the person's stop is theirs.
    block_on(w.engine.stop(&child)).unwrap();

    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(text.contains("its turn was stopped"), "{text}");
    assert_eq!(starter.turns().len(), 2);
}

#[test]
fn a_stop_of_nothing_leaves_no_note_behind() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    assert_eq!(
        block_on(w.engine.stop_by(&child, Some(&w.conv))).unwrap(),
        None
    );

    // The child's next turn, stopped by the person, is told.
    let next = block_on(w.engine.send(&child, "Go on.")).unwrap();
    assert_eq!(block_on(w.engine.stop(&child)).unwrap(), Some(next));
    let all = notices(&w, &w.conv);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[1].contains("its turn was stopped"), "{}", all[1]);
}

#[test]
fn a_close_through_set_conversation_state_of_its_own_child_is_told_to_nobody() {
    let (w, starter) = world("keeper", "never");
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    w.send("Get the docs built in the background.");
    let child = started(&w).pop().unwrap().id;
    end_child(&w, &starter);
    let told = notices(&w, &w.conv).len();

    w.provider.push_tool_call(
        "s1",
        "papote__set_conversation_state",
        json!({ "conversation": child.to_string(), "state": "ended" }),
    );
    w.provider.push_text("Closed it.");
    w.send("Close the docs conversation.");

    let (text, is_error) = result_of(&w, "s1");
    assert!(!is_error, "{text}");
    assert_eq!(conv_of(&w, &child).state, ConversationState::Ended);
    nothing_told(&w, &starter, told);
}

#[test]
fn only_the_own_close_is_covered_a_close_after_a_reopen_is_queued() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    control(&w, "c1", "papote__close_conversation", &child);
    w.provider.push_text("Closed it.");
    w.send("Close the docs conversation.");
    nothing_told(&w, &starter, 1);

    block_on(w.engine.set_state(&child, ConversationState::YourTurn)).unwrap();
    block_on(w.engine.set_state(&child, ConversationState::Ended)).unwrap();

    let [text] = &queued_notices(&w, &w.conv)[..] else {
        panic!("one queued: {:?}", queued_notices(&w, &w.conv))
    };
    assert!(text.contains("is now ended: it was closed"), "{text}");
    assert_eq!(starter.turns().len(), 1, "not woken");
}

#[test]
fn a_close_whose_save_fails_leaves_the_next_close_told() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);

    w.store.fail_commits(true);
    let ended = ConversationState::Ended;
    assert!(block_on(w.engine.set_state_by(&child, ended, Some(&w.conv))).is_err());
    w.store.fail_commits(false);
    block_on(w.engine.set_state(&child, ended)).unwrap();

    assert_eq!(queued_notices(&w, &w.conv).len(), 1, "the person's close");
    assert_eq!(starter.turns().len(), 1);
}

#[test]
fn a_child_that_closes_itself_ends_its_turn_and_wakes_the_parent() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    w.provider.push_tool_call("k1", "papote__close", json!({}));
    w.provider.push_text("All done, closing.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();

    assert_eq!(conv_of(&w, &child).state, ConversationState::Ended);
    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(text.contains("is now ended: it was closed"), "{text}");
    assert!(text.contains("All done, closing."), "{text}");
    assert_eq!(starter.turns().len(), 2, "it woke the parent");
}
