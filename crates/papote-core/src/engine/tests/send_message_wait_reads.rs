//! A `papote.send_message` wait on a queued message looks at the moments its reading is not
//! whole yet: while the save that reads it runs, at a turn's start or during a turn; after
//! that save failed; after its reading's future was dropped, the save landing or not; and
//! between its look for a reader and its look at the queue. Each time it keeps waiting, then
//! follows the turn that did read the message, and a message really taken back is still said so.
//! A dropped reading keeps its message taken: its save may still land, so no second reading nor
//! taking back may cross it.

use super::read_gate::{GatedStore, gated_world};
use super::{World, ask_input, both};
use crate::card::{CardAnswer, QuestionAnswer};
use crate::engine::send_message_wait::{Delivered, WaitGuard};
use crate::engine::{EngineError, Sent};
use crate::fakes::block_on;
use crate::ids::{ConversationId, MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::send_message_wait::WaitEnd;
use crate::store::{ChangeSet, Store};
use crate::time::Clock;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

/// A message left queued in the world's conversation once its turn completed: on the person's
/// turn, as one that slipped in as the turn ended. The turn, and the message.
fn queued_after_a_turn(w: &World) -> (RunId, MessageId) {
    w.provider.push_text("Done.");
    let run = w.send("Hello");
    let late = Message {
        id: MessageId::generate(w.ids.as_ref()),
        conversation_id: w.conv.clone(),
        turn_id: run.clone(),
        role: Role::User,
        status: MessageStatus::Queued,
        created_at: w.clock.now(),
        blocks: vec![Block::Text {
            text: "One more".into(),
        }],
        prompt_sources: None,
        agent: None,
    };
    let id = late.id.clone();
    block_on(w.store.commit(ChangeSet {
        messages: vec![late],
        ..Default::default()
    }))
    .unwrap();
    (run, id)
}

/// A turn of the world's conversation waiting on a question, a message queued in it, and the
/// question's card: (turn, message, card).
fn queued_while_a_card_waits(w: &World) -> (RunId, MessageId, crate::card::Card) {
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    let run = w.send("Pick a database.");
    let card = w.pending_card();
    let m = match block_on(w.engine.send_with(&w.conv, "It is for the tests", &[])) {
        Ok(Sent::Queued(m)) => m,
        other => panic!("not queued: {other:?}"),
    };
    (run, m, card)
}

fn sqlite() -> CardAnswer {
    CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    }
}

/// Another conversation's wait on the world's: it follows the world's queue.
fn follow(w: &World) -> WaitGuard<'_> {
    let sender = ConversationId::parse(&format!("c_{:026}", 999)).unwrap();
    w.engine.waits.begin(&sender, &w.conv).unwrap()
}

/// How the wait on `m` stands now.
async fn look(w: &World, m: &MessageId) -> Option<WaitEnd> {
    let delivered = Delivered::Queued(m.clone());
    w.engine.answer_state(&w.conv, &delivered).await.unwrap()
}

fn answered(w: &World, text: &str) -> Option<WaitEnd> {
    Some(WaitEnd::Answered {
        agent: w.conversation().agent,
        text: Some(text.into()),
    })
}

/// The wait's two looks while the held save of `gate` runs: before its transaction, then after
/// it, before the engine's save returns.
async fn looks_during_the_save(
    w: &World,
    gate: &GatedStore,
    m: &MessageId,
) -> (Option<WaitEnd>, Option<WaitEnd>) {
    gate.before.reached.wait().await;
    let before = look(w, m).await;
    gate.before.release.raise();
    gate.after.reached.wait().await;
    let after = look(w, m).await;
    gate.after.release.raise();
    (before, after)
}

#[test]
fn a_look_while_a_turn_start_saves_the_read_keeps_waiting_then_follows_that_turn() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    gate.hold_reading(&m);
    let (started, looks) = both(
        w.engine.send_queued(&w.conv),
        looks_during_the_save(&w, &gate, &m),
    );
    let next = started.unwrap();
    assert_eq!(looks, (None, None), "being read: the wait goes on");
    w.provider.push_text("Sure.");
    block_on(w.engine.drive(&next)).unwrap();
    assert_eq!(block_on(look(&w, &m)), answered(&w, "Sure."));
}

#[test]
fn a_look_while_a_turn_saves_the_read_keeps_waiting_then_follows_that_turn() {
    let (w, gate) = gated_world();
    let (_, m, card) = queued_while_a_card_waits(&w);
    let _follow = follow(&w);
    gate.hold_reading(&m);
    w.provider.push_text("SQLite then.");
    let resumed = block_on(w.engine.answer_card(&card.id, &sqlite()))
        .unwrap()
        .unwrap();
    let (driven, looks) = both(
        w.engine.drive(&resumed),
        looks_during_the_save(&w, &gate, &m),
    );
    driven.unwrap();
    assert_eq!(looks, (None, None), "being read: the wait goes on");
    assert_eq!(block_on(look(&w, &m)), answered(&w, "SQLite then."));
}

#[test]
fn a_turn_start_that_fails_to_save_the_read_leaves_the_wait_on_the_queue() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    gate.fail_reading(&m);
    assert!(matches!(
        block_on(w.engine.send_queued(&w.conv)),
        Err(EngineError::Store(_))
    ));
    assert_eq!(
        block_on(look(&w, &m)),
        None,
        "still queued: the wait goes on"
    );
    // The next turn that reads it is the one followed.
    w.provider.push_text("Sure.");
    let next = block_on(w.engine.send_queued(&w.conv)).unwrap();
    block_on(w.engine.drive(&next)).unwrap();
    assert_eq!(block_on(look(&w, &m)), answered(&w, "Sure."));
}

#[test]
fn a_turn_that_fails_to_save_the_read_is_not_followed_but_the_turn_that_reads_it_is() {
    let (w, gate) = gated_world();
    let (run, m, card) = queued_while_a_card_waits(&w);
    let _follow = follow(&w);
    gate.fail_reading(&m);
    let resumed = block_on(w.engine.answer_card(&card.id, &sqlite()))
        .unwrap()
        .unwrap();
    assert!(block_on(w.engine.drive(&resumed)).is_err());
    // That turn ends without having read it: its end is not the answer.
    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap(), Some(run.clone()));
    assert_eq!(
        block_on(look(&w, &m)),
        None,
        "still queued: the wait goes on"
    );
    w.provider.push_text("Sure.");
    let next = block_on(w.engine.continue_with_queued(&w.conv, &run))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&next)).unwrap();
    assert_eq!(block_on(look(&w, &m)), answered(&w, "Sure."));
}

/// Polls `fut` until the gated save it starts is held, then drops it: a connection that closed
/// while its request saved.
pub(super) fn dropped_during_the_save<F: Future>(fut: F, gate: &GatedStore) {
    block_on(async {
        let mut fut = pin!(fut);
        poll_fn(|cx| match fut.as_mut().poll(cx) {
            Poll::Ready(_) => panic!("ended before its save was held"),
            Poll::Pending if gate.before.reached.is_raised() => Poll::Ready(()),
            Poll::Pending => Poll::Pending,
        })
        .await;
    });
}

#[test]
fn a_reading_dropped_while_its_save_lands_is_followed_to_its_turn() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    gate.detach_reading(&m);
    dropped_during_the_save(w.engine.send_queued(&w.conv), &gate);
    block_on(gate.land());
    assert_eq!(
        block_on(look(&w, &m)),
        None,
        "read by the dropped reading's turn, which runs"
    );
    let turn = block_on(w.store.open_turn(&w.conv)).unwrap().unwrap();
    w.provider.push_text("Sure.");
    block_on(w.engine.drive(&turn.id)).unwrap();
    assert_eq!(block_on(look(&w, &m)), answered(&w, "Sure."));
}

#[test]
fn a_reading_dropped_before_its_save_keeps_the_wait_while_the_message_is_queued() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    gate.detach_reading(&m);
    dropped_during_the_save(w.engine.send_queued(&w.conv), &gate);
    let queued = block_on(w.store.messages(&w.conv)).unwrap();
    assert!(
        queued
            .iter()
            .any(|q| q.id == m && q.status == MessageStatus::Queued),
        "the save never landed: still queued"
    );
    assert_eq!(
        block_on(look(&w, &m)),
        None,
        "perhaps read, still queued: the wait goes on"
    );
}

#[test]
fn a_reading_dropped_whose_message_is_gone_with_no_read_copy_is_said_taken_back() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    gate.detach_reading(&m);
    dropped_during_the_save(w.engine.send_queued(&w.conv), &gate);
    // The queued row leaves the store, and the dropped reading's copy never came: the store
    // holds neither (the desk is not touched).
    block_on(w.store.commit(ChangeSet {
        messages_removed: vec![(w.conv.clone(), m.clone())],
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(block_on(look(&w, &m)), Some(WaitEnd::TakenBack));
}

/// The messages of the world's conversation that carry `text`.
fn carrying(w: &World, text: &str) -> Vec<Message> {
    let all = block_on(w.store.messages(&w.conv)).unwrap();
    let blocks = vec![Block::Text { text: text.into() }];
    all.into_iter().filter(|m| m.blocks == blocks).collect()
}

#[test]
fn a_reading_dropped_keeps_its_message_from_a_second_reading_and_a_taking_back() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    gate.detach_reading(&m);
    dropped_during_the_save(w.engine.send_queued(&w.conv), &gate);
    // Its save may still land: the message stays taken on the desk.
    assert!(matches!(
        block_on(w.engine.send_queued(&w.conv)),
        Err(EngineError::Conflict(words)) if words == "no message is queued"
    ));
    assert!(matches!(
        block_on(w.engine.unqueue(&w.conv, &m)),
        Err(EngineError::Conflict(words))
            if words.ends_with("was already read by the agent: it can no longer be taken back")
    ));
    block_on(gate.land());
    let copies = carrying(&w, "One more");
    assert_eq!(copies.len(), 1, "read once: {copies:?}");
    assert_ne!(copies[0].id, m);
    assert_eq!(copies[0].status, MessageStatus::Complete);
    assert_eq!(block_on(look(&w, &m)), None, "its turn runs");
    let turn = block_on(w.store.open_turn(&w.conv)).unwrap().unwrap();
    assert_eq!(copies[0].turn_id, turn.id);
    w.provider.push_text("Sure.");
    block_on(w.engine.drive(&turn.id)).unwrap();
    assert_eq!(block_on(look(&w, &m)), answered(&w, "Sure."));
}

#[test]
fn a_message_read_between_the_reader_lookup_and_the_queue_query_is_followed() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    w.provider.push_text("Sure.");
    gate.hold_messages();
    let (seen, ()) = both(look(&w, &m), async {
        // The wait found no reader and is about to read the queue: a turn reads it now.
        gate.messages_read.reached.wait().await;
        let next = w.engine.send_queued(&w.conv).await.unwrap();
        w.engine.drive(&next).await.unwrap();
        gate.messages_read.release.raise();
    });
    assert_eq!(seen, answered(&w, "Sure."));
}

#[test]
fn a_message_taken_back_between_the_two_looks_is_still_said_taken_back() {
    let (w, gate) = gated_world();
    let (_, m) = queued_after_a_turn(&w);
    let _follow = follow(&w);
    gate.hold_messages();
    let (seen, ()) = both(look(&w, &m), async {
        gate.messages_read.reached.wait().await;
        w.engine.unqueue(&w.conv, &m).await.unwrap();
        gate.messages_read.release.raise();
    });
    assert_eq!(seen, Some(WaitEnd::TakenBack));
}
