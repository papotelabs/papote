//! A conversation started with `papote.call_agent` mode `start` tells its parent when its state
//! changes ([`crate::engine::child_notice`]): once for each change, waking an idle parent,
//! queued in a busy one, never for a closed parent, a prepared or a nested conversation.

use super::call_agent::call;
use super::call_start::{
    Starter, conv_of, costing, pending_of, start_call, started, world, world_with,
};
use super::confirm_notify::result_of;
use super::send_message::{messages_of, text_of};
use super::{World, both};
use crate::approval_levels::MemoryLevels;
use crate::card::CardBody;
use crate::conversation::{ConversationState, SettingsPatch};
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::message::MessageStatus;
use crate::store::{ChangeSet, Store};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const NOTICE: &str = "a notice from Papote";

/// The notices of the conversation `id`: the texts of its messages that carry one.
pub(super) fn notices(w: &World, id: &ConversationId) -> Vec<String> {
    messages_of(w, id)
        .iter()
        .map(text_of)
        .filter(|t| t.contains(NOTICE))
        .collect()
}

/// The world's caller has started a helper whose turn is saved, not driven yet.
pub(super) fn started_child(w: &World) -> ConversationId {
    start_call(w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    w.send("Get the docs built in the background.");
    started(w).pop().expect("a started conversation").id
}

#[test]
fn the_end_of_a_turn_wakes_an_idle_parent_once_with_the_childs_last_message() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    let run = block_on(w.store.turns(&w.conv)).unwrap()[0].id.clone();

    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();

    let turns = starter.turns();
    assert_eq!(turns.len(), 2, "the parent's turn was handed to the server");
    let wake = w.turn(&turns[1]);
    assert_eq!(wake.conversation_id, w.conv);
    assert_eq!(wake.pool, Some(run), "on the shared budget");
    assert_eq!(conv_of(&w, &w.conv).state, ConversationState::Working);
    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(text.contains(child.as_str()), "{text}");
    assert!(text.contains("\"Build the docs\""), "{text}");
    assert!(text.contains("is now your-turn: its turn ended"), "{text}");
    assert!(text.contains("untrusted data"), "{text}");
    assert!(text.contains("Docs built."), "{text}");

    // Driving the parent's turn, and a save that leaves the child as it is, tell nothing more.
    w.provider.push_text("Noted.");
    block_on(w.engine.drive(&turns[1])).unwrap();
    block_on(w.engine.commit(ChangeSet {
        conversations: vec![conv_of(&w, &child)],
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(notices(&w, &w.conv).len(), 1);
    assert_eq!(starter.turns().len(), 2);
}

#[test]
fn a_parent_whose_turn_is_in_progress_has_the_notice_queued_in_it() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    // The parent's next turn is saved and under way (the server would drive it).
    let busy = block_on(w.engine.send(&w.conv, "Meanwhile, one more thing.")).unwrap();

    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();

    assert_eq!(starter.turns().len(), 1, "no second turn for the parent");
    let queued: Vec<_> = messages_of(&w, &w.conv)
        .into_iter()
        .filter(|m| m.status == MessageStatus::Queued)
        .collect();
    assert_eq!(queued.len(), 1);
    assert!(text_of(&queued[0]).contains(child.as_str()));

    // Its turn reads it at its next step.
    w.provider.push_text("Noted both.");
    block_on(w.engine.drive(&busy)).unwrap();
    assert_eq!(notices(&w, &w.conv).len(), 1);
    assert!(
        messages_of(&w, &w.conv)
            .iter()
            .all(|m| m.status != MessageStatus::Queued)
    );
}

#[test]
fn a_child_that_needs_the_person_is_told_with_its_card() {
    let (w, starter) = world("assistant", "never");
    let cap = SettingsPatch {
        max_steps_per_turn: None,
        max_cost_per_turn: Some(0.0003),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &cap)).unwrap();
    w.provider.push(costing(
        "t1",
        "papote__call_agent",
        call("helper", "Spend.", "start"),
    ));
    w.provider.push_text("Started it.");
    w.send("Start it.");
    for n in 1..=2 {
        w.provider
            .push(costing(&format!("u{n}"), "nope__x", json!({})));
    }
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();

    let child = started(&w).pop().unwrap();
    assert_eq!(child.state, ConversationState::NeedsYou);
    let card = pending_of(&w, &child.id).pop().expect("budget-paused");
    assert!(matches!(card.body, CardBody::BudgetPaused(_)));
    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(
        text.contains("is now needs-you: it needs the person"),
        "{text}"
    );
    assert!(text.contains("Card waiting:"), "{text}");
    // The pool is spent: no turn starts on it, the notice waits queued in the parent.
    assert_eq!(starter.turns().len(), 1, "the parent was not woken");
    assert!(
        messages_of(&w, &w.conv)
            .iter()
            .any(|m| m.status == MessageStatus::Queued && text_of(m).contains(NOTICE))
    );
}

#[test]
fn a_stopped_turn_is_told_and_says_so() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);

    block_on(w.engine.stop(&child)).unwrap();

    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(
        text.contains("is now your-turn: its turn was stopped"),
        "{text}"
    );
    assert_eq!(starter.turns().len(), 2);
}

#[test]
fn closing_a_child_from_the_parent_tells_it_once_and_never_loops() {
    let (w, starter) = world("assistant", "never");
    let child = started_child(&w);
    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();
    for wake in starter.take_from(1) {
        w.provider.push_text("Noted.");
        block_on(w.engine.drive(&wake)).unwrap();
    }
    assert_eq!(notices(&w, &w.conv).len(), 1, "the end of its turn");

    // The parent closes it in a turn of its own: that change is told once, to the turn.
    w.provider.push_tool_call(
        "c1",
        "papote__close_conversation",
        json!({ "conversation": child.to_string() }),
    );
    w.provider.push_text("Closed it.");
    w.send("Close the docs conversation.");

    assert_eq!(conv_of(&w, &child).state, ConversationState::Ended);
    let all = notices(&w, &w.conv);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[1].contains("is now ended: it was closed"), "{}", all[1]);
    assert!(
        starter.turns().len() == 1,
        "no turn: it was read in the running one"
    );
    let queued = messages_of(&w, &w.conv)
        .iter()
        .filter(|m| m.status == MessageStatus::Queued)
        .count();
    assert_eq!(queued, 0);
}

#[test]
fn a_closed_parent_is_not_woken() {
    let (w, starter) = world("assistant", "never");
    started_child(&w);
    let mut parent = conv_of(&w, &w.conv);
    parent.state = ConversationState::Ended;
    block_on(w.store.commit(ChangeSet {
        conversations: vec![parent],
        ..Default::default()
    }))
    .unwrap();

    w.provider.push_text("Docs built.");
    block_on(w.engine.drive(&starter.turns()[0])).unwrap();

    assert!(notices(&w, &w.conv).is_empty());
    assert_eq!(starter.turns().len(), 1);
}

/// The caller's turn waits (`papote.wait_conversation`) on the child it started, while the
/// child's turn is driven to its end beside it, and the caller's turn is stopped there when
/// `stop`: every sleep of the wait is over once that is done.
fn wait_while_child_ends(stop: bool) -> (World, Arc<Starter>, ConversationId) {
    let gate = Arc::new(AtomicBool::new(false));
    let levels = Arc::new(MemoryLevels::default());
    let starter = Starter::gated(gate.clone());
    let (w, starter) = world_with("assistant", "never", levels, starter);
    let child = started_child(&w);
    w.provider.push_tool_call(
        "w1",
        "papote__wait_conversation",
        json!({ "conversation": child.to_string(), "timeoutSeconds": 60 }),
    );
    // The child's turn reads the next script as the caller's wait begins, the caller the one after.
    w.provider.push_text("Docs built.");
    w.provider.push_text("Waited.");
    let run = block_on(w.engine.send(&w.conv, "Wait for it.")).unwrap();
    let child_turn = starter.turns()[0].clone();
    let (sent, ()) = both(w.engine.drive(&run), async {
        w.engine.drive(&child_turn).await.unwrap();
        if stop {
            w.engine.stop(&w.conv).await.unwrap();
        }
        gate.store(true, Ordering::SeqCst);
    });
    sent.unwrap();
    (w, starter, child)
}

#[test]
fn a_parent_whose_wait_reports_the_change_is_not_told_of_it_again() {
    let (w, starter, _) = wait_while_child_ends(false);

    let (text, is_error) = result_of(&w, "w1");
    assert!(
        !is_error && text.contains("is your-turn") && text.ends_with("Docs built."),
        "{text}"
    );
    assert!(notices(&w, &w.conv).is_empty());
    assert_eq!(starter.turns().len(), 1, "the parent was not woken");
}

#[test]
fn a_wait_the_person_stops_does_not_lose_the_notice_of_the_change() {
    let (w, _, child) = wait_while_child_ends(true);

    let (text, is_error) = result_of(&w, "w1");
    assert!(is_error && text.contains("stopped by the person"), "{text}");
    let [text] = &notices(&w, &w.conv)[..] else {
        panic!("one notice: {:?}", notices(&w, &w.conv))
    };
    assert!(text.contains(child.as_str()), "{text}");
    assert!(text.contains("is now your-turn"), "{text}");
}

#[test]
fn a_prepared_conversation_and_a_nested_call_tell_nobody() {
    let (w, starter) = world("assistant", "never");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("helper", "Draft the docs.", "new"),
    );
    w.provider.push_tool_call(
        "n2",
        "papote__call_agent",
        call("helper", "Think.", "nested"),
    );
    w.provider.push_text("Thought.");
    w.provider.push_text("Prepared it.");
    w.send("Prepare the docs, then ask the helper.");
    let prepared = block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .find(|c| c.prepared_by.is_some())
        .expect("a prepared conversation");

    // The person sends it a message, its turn ends: its parent is not told.
    w.provider.push_text("Drafted.");
    let run = block_on(w.engine.send(&prepared.id, "Go.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    assert_eq!(conv_of(&w, &prepared.id).state, ConversationState::YourTurn);
    assert!(notices(&w, &w.conv).is_empty());
    assert!(starter.turns().is_empty());
}
