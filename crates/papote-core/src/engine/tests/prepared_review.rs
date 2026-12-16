//! The person's review of a conversation an agent prepared, its task unsent: rejecting it
//! (deleted, restorable, the preparer told at its next step), choosing where it works, setting
//! its tags, and renaming it or changing its choice; each refused once the task was sent where
//! the review alone allows it.

use super::World;
use super::call_agent::{call, world_with_helper};
use super::call_folder::{calling_world, prepare};
use crate::call_agent::prepared_link;
use crate::card::{Card, CardBody, CardStatus};
use crate::choice::{ChoicePatch, Effort};
use crate::conversation::{Conversation, TurnStatus, WorkPlace};
use crate::engine::EngineError;
use crate::engine::lifecycle::DEFAULT_UNDO_WINDOW_MS;
use crate::fakes::block_on;
use crate::message::Block;
use crate::notify::NotifyAction;
use crate::path;
use crate::store::Store;
use crate::view::{PatchOp, Topic};

/// The caller's turn prepares a conversation for `helper` with `task`, in mode `new`.
fn prepared(w: &World, task: &str) -> Conversation {
    prepare(w, "t1", "helper", call("helper", task, "new")).0
}

/// Sends the task in `id` as the person would, and lets its turn run to its end.
fn send_task(w: &mut World, id: &Conversation) {
    let caller = std::mem::replace(&mut w.conv, id.id.clone());
    w.provider.push_text("On it.");
    let run = w.send(id.next_message.as_deref().unwrap_or("Go."));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    w.conv = caller;
}

/// The text the caller's next step was sent last: where the notes go.
fn callers_next_step(w: &World) -> String {
    w.provider.push_text("Noted.");
    w.send("What now?");
    let request = w.provider.requests().pop().expect("a request");
    let Some(Block::Text { text }) = request.messages.last().and_then(|m| m.blocks.last()) else {
        panic!("{request:?}")
    };
    text.clone()
}

/// The caller's "Conversation prepared" card for `conv`: the one whose button opens it.
fn prepared_card(w: &World, conv: &Conversation) -> Card {
    let slug = conv.workspace.as_ref().expect("a workspace");
    let link = prepared_link(slug, &conv.id);
    block_on(w.store.cards(&w.conv))
        .unwrap()
        .into_iter()
        .find(|c| {
            matches!(&c.body, CardBody::Notification(d)
                if matches!(&d.action, Some(NotifyAction::Link { link: to, .. }) if *to == link))
        })
        .expect("the card of the call")
}

fn conflict<T: std::fmt::Debug>(r: Result<T, EngineError>) {
    assert!(matches!(r, Err(EngineError::Conflict(_))), "{r:?}");
}

fn invalid<T: std::fmt::Debug>(r: Result<T, EngineError>, says: &str) {
    match r {
        Err(EngineError::Invalid(why)) => assert!(why.contains(says), "{why}"),
        other => panic!("not invalid: {other:?}"),
    }
}

#[test]
fn rejecting_deletes_it_restorably_and_tells_the_preparer_at_its_next_step() {
    let w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    block_on(
        w.engine
            .reject_prepared(&conv.id, Some("  Not now:\nthe build is red.  ")),
    )
    .unwrap();
    assert_eq!(block_on(w.store.conversation(&conv.id)).unwrap(), None);

    let note = callers_next_step(&w);
    assert!(
        note.starts_with("[Papote: the person rejected the conversation \"Review the change\""),
        "{note}"
    );
    assert!(note.contains(conv.id.as_str()), "{note}");
    assert!(
        note.ends_with("Their reason: Not now: the build is red.]"),
        "{note}"
    );
    // Told once.
    assert!(!callers_next_step(&w).contains("rejected"));

    // Restorable as a deletion is, and still unsent.
    let back = block_on(w.engine.restore(&conv.id)).unwrap();
    assert_eq!(back.next_message, conv.next_message);
    assert_eq!(back.message_count, 0);

    // Without a reason the note says so.
    block_on(w.engine.reject_prepared(&conv.id, Some("   "))).unwrap();
    assert!(callers_next_step(&w).contains("They gave no reason."));
}

#[test]
fn the_card_of_the_call_is_declined_by_a_rejection_and_stays_so_once_purged() {
    let w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    assert_eq!(prepared_card(&w, &conv).status, None, "waits for nobody");

    block_on(w.engine.reject_prepared(&conv.id, None)).unwrap();
    let card = prepared_card(&w, &conv);
    assert_eq!(card.status, Some(CardStatus::Declined));
    assert!(card.settled_at.is_some());
    let set = PatchOp::set(path!["cards", card.id.to_string()], &card);
    assert!(
        w.sink
            .ops()
            .contains(&(Topic::Conversation(w.conv.clone()), set)),
        "published"
    );

    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    assert_eq!(
        block_on(w.engine.purge_due()).unwrap(),
        vec![conv.id.clone()]
    );
    assert_eq!(
        prepared_card(&w, &conv).status,
        Some(CardStatus::Declined),
        "kept"
    );
}

#[test]
fn an_undo_before_the_note_is_sent_takes_it_back_and_says_the_conversation_is_back() {
    let w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    block_on(w.engine.reject_prepared(&conv.id, Some("Not now."))).unwrap();
    block_on(w.engine.restore(&conv.id)).unwrap();

    let card = prepared_card(&w, &conv);
    assert_eq!(
        (card.status, card.settled_at),
        (None, None),
        "no longer rejected"
    );
    let note = callers_next_step(&w);
    assert!(
        note.starts_with(
            "[Papote: the person undid their rejection of the conversation \"Review the change\""
        ),
        "{note}"
    );
    assert!(note.contains(conv.id.as_str()), "{note}");
    assert!(!note.contains("the person rejected"), "taken back: {note}");
    assert!(!note.contains("Not now."), "{note}");
    // Told once.
    assert!(!callers_next_step(&w).contains("undid"));
}

#[test]
fn an_undo_after_the_note_was_sent_sends_a_second_note() {
    let w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    block_on(w.engine.reject_prepared(&conv.id, None)).unwrap();
    assert!(callers_next_step(&w).contains("the person rejected"));

    block_on(w.engine.restore(&conv.id)).unwrap();
    assert_eq!(prepared_card(&w, &conv).status, None);
    let note = callers_next_step(&w);
    assert!(note.contains("undid their rejection"), "{note}");
    assert!(note.contains("it is back, its task still unsent"), "{note}");

    // Rejected again, then undone again: the second rejection's note is the one taken back.
    block_on(w.engine.reject_prepared(&conv.id, Some("Later."))).unwrap();
    block_on(w.engine.restore(&conv.id)).unwrap();
    let note = callers_next_step(&w);
    assert!(note.contains("undid their rejection"), "{note}");
    assert!(!note.contains("Later."), "{note}");
}

#[test]
fn a_plain_deletion_undone_tells_nobody_and_leaves_the_card() {
    let w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    block_on(w.engine.delete(&conv.id)).unwrap();
    assert_eq!(prepared_card(&w, &conv).status, None);
    block_on(w.engine.restore(&conv.id)).unwrap();
    assert_eq!(prepared_card(&w, &conv).status, None);
    let note = callers_next_step(&w);
    assert!(
        !note.contains("rejection") && !note.contains("rejected"),
        "{note}"
    );
}

#[test]
fn a_note_in_flight_is_never_taken_back() {
    let w = world_with_helper(false);
    let is = |text: &'static str| move |note: &str| note == text;
    w.engine.push_note(&w.conv, "a".into());
    let (_, sent) = w.engine.peek_notes(&w.conv).unwrap();
    w.engine.push_note(&w.conv, "b".into());
    assert!(!w.engine.withdraw_note(&w.conv, is("a")), "on its way");
    assert!(w.engine.withdraw_note(&w.conv, is("b")));
    assert!(!w.engine.withdraw_note(&w.conv, is("b")), "once");
    w.engine.push_note(&w.conv, "c".into());
    w.engine.drop_notes(&w.conv, sent);
    // `a` went, `c` stays; nothing is in flight any more.
    assert_eq!(w.engine.permits().notes[&w.conv], vec!["c".to_owned()]);
    assert!(w.engine.withdraw_note(&w.conv, is("c")));
    assert!(!w.engine.permits().notes.contains_key(&w.conv));
}

#[test]
fn rejecting_is_refused_once_the_task_was_sent_and_for_a_conversation_no_agent_prepared() {
    let mut w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    send_task(&mut w, &conv);
    conflict(block_on(w.engine.reject_prepared(&conv.id, None)));
    assert!(block_on(w.store.conversation(&conv.id)).unwrap().is_some());

    invalid(
        block_on(w.engine.reject_prepared(&w.conv, None)),
        "not prepared by an agent",
    );
    let long = "x".repeat(2_001);
    let other = prepared(&w, "Review it again.");
    invalid(
        block_on(w.engine.reject_prepared(&other.id, Some(&long))),
        "reason",
    );
    assert!(block_on(w.store.conversation(&other.id)).unwrap().is_some());
}

#[test]
fn the_folder_is_switched_before_the_send_and_not_after() {
    let mut w = calling_world(true);
    let conv = prepared(&w, "Review the change.");
    let caller = w.conversation();
    assert!(caller.owns_working_folder());
    assert_eq!(conv.working_folder, None);

    let shared = block_on(w.engine.set_work_place(&conv.id, WorkPlace::Shared)).unwrap();
    assert_eq!(shared.working_folder, caller.working_folder, "a copy");
    assert!(!shared.own_working_folder);
    assert!(
        shared
            .prepared_by
            .as_ref()
            .is_some_and(|by| by.shared_folder)
    );
    let saved = block_on(w.store.conversation(&conv.id)).unwrap().unwrap();
    assert_eq!(saved, shared, "saved");

    let own = block_on(w.engine.set_work_place(&conv.id, WorkPlace::Own)).unwrap();
    assert!(own.own_working_folder);
    assert_eq!(own.working_folder, None, "made before its first turn");
    assert!(own.prepared_by.as_ref().is_some_and(|by| !by.shared_folder));

    let ws = block_on(w.engine.set_work_place(&conv.id, WorkPlace::Workspace)).unwrap();
    assert!(!ws.own_working_folder && ws.working_folder.is_none());
    let same = block_on(w.engine.set_work_place(&conv.id, WorkPlace::Workspace)).unwrap();
    assert_eq!(same, ws, "the same place changes nothing");

    block_on(w.engine.set_work_place(&conv.id, WorkPlace::Shared)).unwrap();
    send_task(&mut w, &conv);
    conflict(block_on(
        w.engine.set_work_place(&conv.id, WorkPlace::Workspace),
    ));
    invalid(
        block_on(w.engine.set_work_place(&w.conv, WorkPlace::Own)),
        "not prepared by an agent",
    );
}

#[test]
fn no_folder_to_share_and_no_filler_to_make_one_are_refused() {
    let w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    invalid(
        block_on(w.engine.set_work_place(&conv.id, WorkPlace::Own)),
        "no plugin",
    );
    invalid(
        block_on(w.engine.set_work_place(&conv.id, WorkPlace::Shared)),
        "no working folder",
    );
    let saved = block_on(w.store.conversation(&conv.id)).unwrap().unwrap();
    assert_eq!(saved, conv, "unchanged");
}

#[test]
fn tags_title_and_choice_are_set_on_the_unsent_task_and_kept_by_the_send() {
    let mut w = world_with_helper(false);
    let conv = prepared(&w, "Review the change.");
    let tags = |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).to_owned()).collect() };

    let tagged = block_on(
        w.engine
            .set_tags(&conv.id, &tags(&["Needs  Review", "BUG", "bug"])),
    )
    .unwrap();
    assert_eq!(tagged.tags, tags(&["needs-review", "bug"]));
    let thirteen: Vec<String> = (0..13).map(|i| format!("t{i}")).collect();
    invalid(
        block_on(w.engine.set_tags(&conv.id, &thirteen)),
        "at most 12",
    );

    let renamed = block_on(w.engine.rename_conversation(&conv.id, "Review it")).unwrap();
    assert_eq!(renamed.title, "Review it");
    let patch = ChoicePatch {
        agent: Some("assistant".into()),
        effort: Some(Some(Effort::High)),
        ..Default::default()
    };
    let chosen = block_on(w.engine.choose(&conv.id, &patch)).unwrap();
    assert_eq!(
        (chosen.agent.as_str(), chosen.effort),
        ("assistant", Some(Effort::High))
    );
    // Still the prepared, unsent task.
    assert_eq!(chosen.next_message, conv.next_message);
    assert_eq!(chosen.prepared_by, conv.prepared_by);
    assert_eq!(chosen.tags, tags(&["needs-review", "bug"]));

    send_task(&mut w, &conv);
    let sent = block_on(w.store.conversation(&conv.id)).unwrap().unwrap();
    assert_eq!(sent.title, "Review it", "the first message gives no title");
    assert_eq!(sent.agent, "assistant");
    assert_eq!(sent.tags, tags(&["needs-review", "bug"]));
    // Tags stay the person's to change after the send.
    let after = block_on(w.engine.set_tags(&conv.id, &[])).unwrap();
    assert!(after.tags.is_empty());
}
