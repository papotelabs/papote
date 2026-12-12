//! A turn's loop and the short actions on its conversation (a send, a choice, a card answer)
//! that hold it a moment: the loop waits them out rather than leave its turn `working`, and a
//! stop that already happened is not refused by one.

use super::world;
use crate::conversation::{ConversationState, TurnStatus};
use crate::fakes::{Script, block_on};
use crate::provider::ProviderEvent;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

#[test]
fn the_loop_waits_out_a_short_hold_instead_of_leaving_its_turn_running() {
    let w = world();
    w.provider.push_text("Hello there.");
    let run = block_on(w.engine.send(&w.conv, "Hi.")).unwrap();
    // A `conversation.choose` (or a move, a card answer) right after the send.
    let short = w.engine.hold(&w.conv).unwrap();

    let mut cx = Context::from_waker(Waker::noop());
    let mut drive = pin!(w.engine.drive(&run));
    assert!(drive.as_mut().poll(&mut cx).is_pending(), "it waits");
    drop(short);
    let Poll::Ready(driven) = drive.as_mut().poll(&mut cx) else {
        panic!("the loop did not run once the hold was released");
    };
    driven.unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn a_stop_is_not_refused_by_a_send_that_got_in_after_the_loop_let_go() {
    let w = world();
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Half".into(),
        ))]));
    let run = block_on(w.engine.send(&w.conv, "Go.")).unwrap();

    let mut cx = Context::from_waker(Waker::noop());
    let mut drive = pin!(w.engine.drive(&run));
    let mut stop = pin!(w.engine.stop(&w.conv));
    assert!(drive.as_mut().poll(&mut cx).is_pending(), "it streams");
    assert!(
        stop.as_mut().poll(&mut cx).is_pending(),
        "it waits on the loop"
    );
    let Poll::Ready(driven) = drive.as_mut().poll(&mut cx) else {
        panic!("the loop did not see the stop");
    };
    driven.unwrap();
    // The person's next `send` takes the conversation before the stop resumes.
    let send = w.engine.hold(&w.conv).unwrap();
    let Poll::Ready(stopped) = stop.as_mut().poll(&mut cx) else {
        panic!("the stop waits on the send");
    };
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    drop(send);
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
}
