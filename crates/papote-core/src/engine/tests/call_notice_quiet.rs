//! A started conversation closed or deleted by someone other than its direct parent
//! ([`crate::engine::child_notice`], [`crate::engine::child_deleted`]): its parent is not woken;
//! the notice is queued, read with its next message or at the next step of its turn in progress,
//! and never gives a turn at its last step an extra step or turn. Waits follow the same rule.

use super::call_notice::{notices, started_child};
use super::call_notice_own::{end_child, queued_notices};
use super::call_start::{conv_of, start_call, started, world};
use super::confirm_notify::result_of;
use super::{World, both};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::{ConversationState, PreparedBy};
use crate::engine::lifecycle::DEFAULT_UNDO_WINDOW_MS;
use crate::fakes::{Script, block_on};
use crate::ids::ConversationId;
use crate::provider::ProviderEvent;
use crate::store::{ChangeSet, Store};
use serde_json::json;

const ENDED: ConversationState = ConversationState::Ended;

/// The one notice queued in conversation `id`.
fn one_queued(w: &World, id: &ConversationId) -> String {
    let queued = queued_notices(w, id);
    let [text] = &queued[..] else {
        panic!("one queued notice: {queued:?}")
    };
    text.clone()
}

#[test]
fn a_close_by_the_person_is_queued_and_read_with_the_next_message() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);

    block_on(w.engine.set_state(&child, ENDED)).unwrap();

    let text = one_queued(&w, &w.conv);
    assert!(text.contains("is now ended: it was closed"), "{text}");
    assert!(text.contains("Docs built."), "{text}");
    assert_eq!(starter.turns().len(), 1, "the parent was not woken");
    assert_eq!(conv_of(&w, &w.conv).state, ConversationState::YourTurn);

    w.provider.push_text("Noted.");
    w.send("Anything new?");
    assert!(queued_notices(&w, &w.conv).is_empty(), "read");
    let asked = serde_json::to_string(&w.provider.requests().last().unwrap().messages).unwrap();
    assert!(asked.contains("it was closed"), "{asked}");
}

#[test]
fn a_close_by_another_conversation_is_queued_not_woken() {
    let (mut w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    let parent = w.conv.clone();
    super::agents::start_with(&mut w, "keeper");
    let never = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("never").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &never)).unwrap();
    w.provider.push_tool_call(
        "s1",
        "papote__set_conversation_state",
        json!({ "conversation": child.to_string(), "state": "ended" }),
    );
    w.provider.push_text("Closed it.");
    w.send("Close the docs conversation.");
    let (text, is_error) = result_of(&w, "s1");
    assert!(!is_error, "{text}");
    let other = std::mem::replace(&mut w.conv, parent);

    assert!(one_queued(&w, &w.conv).contains("it was closed"));
    assert!(notices(&w, &other).is_empty(), "the closer started nothing");
    assert_eq!(starter.turns().len(), 1, "the parent was not woken");
}

#[test]
fn a_grandparent_closing_a_grandchild_queues_the_notice_in_its_parent() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    let mut grandchild = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap();
    grandchild.prepared_by = Some(PreparedBy {
        conversation: child.clone(),
        agent: "helper".into(),
        shared_folder: false,
        started: true,
    });
    grandchild.state = ConversationState::YourTurn;
    block_on(w.store.commit(ChangeSet {
        conversations: vec![grandchild.clone()],
        ..Default::default()
    }))
    .unwrap();
    let told = notices(&w, &w.conv).len();

    w.provider.push_tool_call(
        "c1",
        "papote__close_conversation",
        json!({ "conversation": grandchild.id.to_string() }),
    );
    w.provider.push_text("Closed it.");
    w.send("Close the grandchild.");

    let (text, is_error) = result_of(&w, "c1");
    assert!(!is_error, "{text}");
    assert!(one_queued(&w, &child).contains(grandchild.id.as_str()));
    assert_eq!(
        notices(&w, &w.conv).len(),
        told,
        "the grandparent hears nothing"
    );
    assert_eq!(starter.turns().len(), 1, "nobody was woken");
}

#[test]
fn a_running_parent_reads_a_close_at_its_next_step() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    let busy = block_on(w.engine.send(&w.conv, "Meanwhile, one more thing.")).unwrap();

    block_on(w.engine.set_state(&child, ENDED)).unwrap();
    assert_eq!(queued_notices(&w, &w.conv).len(), 1);
    w.provider.push_text("Noted both.");
    block_on(w.engine.drive(&busy)).unwrap();

    assert!(queued_notices(&w, &w.conv).is_empty(), "read at its step");
    let asked = serde_json::to_string(&w.provider.requests().last().unwrap().messages).unwrap();
    assert!(asked.contains("it was closed"), "{asked}");
    assert_eq!(starter.turns().len(), 1);
}

#[test]
fn a_close_during_the_last_step_gives_the_parent_no_extra_step_nor_turn() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    w.provider.push(Script::Paused(vec![
        Ok(ProviderEvent::TextDelta("All wrapped up.".into())),
        Ok(ProviderEvent::Usage(Default::default())),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ]));
    let calls = w.provider.requests().len();
    let run = block_on(w.engine.send(&w.conv, "Wrap up.")).unwrap();

    // The person closes the child while the parent's model answers its last step.
    let (driven, closed) = both(w.engine.drive(&run), w.engine.set_state(&child, ENDED));
    driven.unwrap();
    closed.unwrap();

    assert_eq!(w.provider.requests().len(), calls + 1, "no extra step");
    assert_eq!(conv_of(&w, &w.conv).state, ConversationState::YourTurn);
    assert!(one_queued(&w, &w.conv).contains("it was closed"));
    assert_eq!(starter.turns().len(), 1, "no extra turn");
    assert_eq!(
        block_on(w.engine.continue_with_queued(&w.conv, &run)).unwrap(),
        None
    );
}

#[test]
fn a_wait_on_a_closed_child_still_answers() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);
    block_on(w.engine.set_state(&child, ENDED)).unwrap();

    w.provider.push_tool_call(
        "w1",
        "papote__wait_conversation",
        json!({ "conversation": child.to_string() }),
    );
    w.provider.push_text("Waited.");
    w.send("Wait for the docs.");

    let (text, is_error) = result_of(&w, "w1");
    assert!(!is_error && text.contains("is ended"), "{text}");
    assert!(queued_notices(&w, &w.conv).is_empty(), "read by that turn");
    assert_eq!(starter.turns().len(), 1);
}

#[test]
fn a_close_held_during_a_wait_is_queued_after_it_and_never_wakes() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);

    let waiting = w.engine.child_notes.begin_wait(&w.conv, &child);
    block_on(w.engine.set_state(&child, ENDED)).unwrap();
    assert!(queued_notices(&w, &w.conv).is_empty(), "held by the wait");
    // The wait answered another state: the close is told after it, the quiet way.
    let your_turn = ConversationState::YourTurn;
    w.engine.child_notes.report(&w.conv, &child, your_turn);
    block_on(w.engine.finish_wait(waiting));

    assert!(one_queued(&w, &w.conv).contains("it was closed"));
    assert_eq!(starter.turns().len(), 1, "not woken");
}

#[test]
fn the_parents_own_close_drops_what_its_wait_held() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    let waiting = w.engine.child_notes.begin_wait(&w.conv, &child);
    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();
    assert!(notices(&w, &w.conv).is_empty(), "the turn end is held");

    block_on(w.engine.set_state_by(&child, ENDED, Some(&w.conv))).unwrap();
    block_on(w.engine.finish_wait(waiting));

    assert!(
        notices(&w, &w.conv).is_empty(),
        "{:?}",
        notices(&w, &w.conv)
    );
    assert_eq!(starter.turns().len(), 1);
}

#[test]
fn a_deletion_is_queued_once_purged_and_offers_nothing_to_read() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);

    block_on(w.engine.delete(&child)).unwrap();
    assert!(
        queued_notices(&w, &w.conv).is_empty(),
        "undoable: nothing yet"
    );
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    assert_eq!(block_on(w.engine.purge_due()).unwrap(), vec![child.clone()]);

    let text = one_queued(&w, &w.conv);
    assert!(
        text.contains(child.as_str()) && text.contains("was deleted"),
        "{text}"
    );
    assert!(text.contains("Docs built."), "{text}");
    assert!(!text.contains("read_conversation"), "{text}");
    assert_eq!(starter.turns().len(), 1, "not woken");
}

#[test]
fn an_undone_deletion_tells_nothing() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    end_child(&w, &starter);

    block_on(w.engine.delete(&child)).unwrap();
    block_on(w.engine.restore(&child)).unwrap();
    assert_eq!(block_on(w.engine.finish_deletions()).unwrap(), 0);

    assert!(queued_notices(&w, &w.conv).is_empty());
    assert_eq!(notices(&w, &w.conv).len(), 1, "only the end of its turn");
}

#[test]
fn the_parents_own_deletion_tells_it_nothing() {
    let (w, starter) = world("keeper", "never");
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    w.send("Get the docs built in the background.");
    let child = started(&w).pop().unwrap().id;
    end_child(&w, &starter);
    let told = notices(&w, &w.conv).len();

    w.provider.push_tool_call(
        "d1",
        "papote__delete_conversation",
        json!({ "conversation": child.to_string() }),
    );
    w.provider.push_text("Deleted it.");
    w.send("Delete the docs conversation.");
    let (text, is_error) = result_of(&w, "d1");
    assert!(!is_error, "{text}");
    assert_eq!(block_on(w.engine.finish_deletions()).unwrap(), 1);

    assert!(queued_notices(&w, &w.conv).is_empty());
    assert_eq!(notices(&w, &w.conv).len(), told);
    assert_eq!(starter.turns().len(), 1);
}
