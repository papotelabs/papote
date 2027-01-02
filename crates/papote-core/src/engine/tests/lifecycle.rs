//! The person's changes to a conversation's life: done, ended, reopened, deleted with Undo.

use super::{World, ask_input, both, world};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::engine::lifecycle::DEFAULT_UNDO_WINDOW_MS;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::path;
use crate::store::Store;
use crate::view::{PatchOp, Topic};
use ConversationState::{Done, Ended, NeedsYou, Working, YourTurn};

fn set(w: &World, state: ConversationState) -> Result<ConversationState, EngineError> {
    block_on(w.engine.set_state(&w.conv, state)).map(|c| c.state)
}

/// A world whose conversation waits on a question card.
fn waiting_world() -> World {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick one.");
    assert_eq!(w.conversation().state, NeedsYou);
    w
}

fn conflict<T: std::fmt::Debug>(r: Result<T, EngineError>) {
    assert!(matches!(r, Err(EngineError::Conflict(_))), "{r:?}");
}

fn deleted_ids(w: &World) -> Vec<ConversationId> {
    block_on(w.store.deleted_conversations())
        .unwrap()
        .into_iter()
        .map(|d| d.conversation.id)
        .collect()
}

#[test]
fn the_person_marks_done_ends_and_reopens() {
    let w = world();
    assert_eq!(set(&w, Done), Ok(Done));
    assert_eq!(w.conversation().state, Done);
    assert_eq!(set(&w, YourTurn), Ok(YourTurn), "reopen a done one");
    assert_eq!(set(&w, Ended), Ok(Ended), "end from your-turn");
    assert_eq!(set(&w, YourTurn), Ok(YourTurn), "reopen an ended one");
    assert_eq!(set(&w, Done), Ok(Done));
    assert_eq!(set(&w, Ended), Ok(Ended), "end a done one");
    assert_eq!(w.conversation().state, Ended);
}

#[test]
fn a_change_is_published_on_every_topic_of_the_conversation() {
    let w = world();
    set(&w, Done).unwrap();
    let conv = w.conversation();
    let key = conv.id.to_string();
    let ops = w.sink.ops();
    let header = PatchOp::set(path!["conversations", key.as_str()], &conv);
    assert!(ops.contains(&(Topic::Conversations, header.clone())));
    assert!(ops.contains(&(Topic::Workspace(w.slug.clone()), header)));
    let own = PatchOp::set(path!["conversation"], &conv);
    assert!(ops.contains(&(w.topic(), own)));
}

#[test]
fn setting_the_same_state_changes_nothing() {
    let w = world();
    let before = w.conversation();
    let published = w.sink.ops().len();
    assert_eq!(set(&w, YourTurn), Ok(YourTurn));
    assert_eq!(w.conversation(), before);
    assert_eq!(w.sink.ops().len(), published);
}

#[test]
fn the_engine_states_cannot_be_set() {
    let w = world();
    for state in [Working, NeedsYou] {
        let r = set(&w, state);
        assert!(matches!(r, Err(EngineError::Invalid(_))), "{r:?}");
    }
}

#[test]
fn an_ended_conversation_is_reopened_not_marked_done() {
    let w = world();
    set(&w, Ended).unwrap();
    conflict(set(&w, Done));
    assert_eq!(w.conversation().state, Ended);
}

#[test]
fn no_change_while_a_turn_runs() {
    let w = world();
    let _run = block_on(w.engine.send(&w.conv, "Hi.")).unwrap();
    assert_eq!(w.conversation().state, Working);
    for state in [Done, Ended, YourTurn] {
        conflict(set(&w, state));
    }
    conflict(block_on(w.engine.delete(&w.conv)));
    assert_eq!(w.conversation().state, Working);
}

#[test]
fn no_change_while_a_card_waits() {
    let w = waiting_world();
    for state in [Done, Ended, YourTurn] {
        conflict(set(&w, state));
    }
    assert_eq!(w.conversation().state, NeedsYou);
}

#[test]
fn a_message_to_a_done_conversation_resumes_it() {
    let w = world();
    set(&w, Done).unwrap();
    w.provider.push_text("Back.");
    let run = w.send("One more thing.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, YourTurn);
}

#[test]
fn a_message_to_an_ended_conversation_is_refused_until_reopened() {
    let w = world();
    set(&w, Ended).unwrap();
    let sent = block_on(w.engine.send(&w.conv, "Hello?"));
    // Its own error, which the shell tells apart by `data.reason`, not by its words.
    assert!(matches!(sent, Err(EngineError::Ended)), "{sent:?}");
    set(&w, YourTurn).unwrap();
    w.provider.push_text("Hi.");
    w.send("Hello?");
    assert_eq!(w.conversation().state, YourTurn);
}

#[test]
fn delete_hides_the_conversation_at_once_and_tells_the_lists() {
    let w = world();
    w.provider.push_text("Hi.");
    w.send("Hello.");
    block_on(w.engine.delete(&w.conv)).unwrap();

    let all = block_on(w.engine.conversations_snapshot()).unwrap();
    assert!(!all.conversations.contains_key(&w.conv));
    let ws = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(!ws.conversations.contains_key(&w.conv));
    let gone = PatchOp::set(
        path!["conversations", w.conv.to_string()],
        &None::<crate::conversation::Conversation>,
    );
    let ops = w.sink.ops();
    assert!(ops.contains(&(Topic::Conversations, gone.clone())));
    assert!(ops.contains(&(Topic::Workspace(w.slug.clone()), gone)));

    // Every action on it now finds nothing.
    let r = block_on(w.engine.send(&w.conv, "Still there?"));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
    let r = block_on(w.engine.conversation_snapshot(&w.conv));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
    let r = block_on(w.engine.delete(&w.conv));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
}

#[test]
fn restore_within_the_window_brings_it_back_whole() {
    let w = world();
    w.provider.push_text("Hi.");
    w.send("Hello.");
    let before = w.conversation();
    let messages = w.messages();
    block_on(w.engine.delete(&w.conv)).unwrap();
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS - 100);

    assert_eq!(block_on(w.engine.purge_due()).unwrap(), Vec::new());
    let restored = block_on(w.engine.restore(&w.conv)).unwrap();
    assert_eq!(restored, before);
    assert_eq!(w.conversation(), before);
    assert_eq!(w.messages(), messages);
    let all = block_on(w.engine.conversations_snapshot()).unwrap();
    assert_eq!(all.conversations[&w.conv], Some(before.clone()));
    let back = PatchOp::set(path!["conversations", w.conv.to_string()], &before);
    assert!(w.sink.ops().contains(&(Topic::Conversations, back)));
    assert!(deleted_ids(&w).is_empty());
}

#[test]
fn restore_of_a_conversation_not_deleted_finds_nothing() {
    let w = world();
    let r = block_on(w.engine.restore(&w.conv));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
}

#[test]
fn after_the_window_it_is_purged_for_good() {
    let w = world();
    w.provider.push_text("Hi.");
    let run = w.send("Hello.");
    let other = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    w.engine.origin_desk().lend(&w.conv, "docs.stripe.com");
    w.engine.origin_desk().lend(&other, "a.org");
    block_on(w.engine.delete(&w.conv)).unwrap();
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);

    conflict(block_on(w.engine.restore(&w.conv)));
    assert_eq!(
        block_on(w.engine.purge_due()).unwrap(),
        vec![w.conv.clone()]
    );
    assert!(deleted_ids(&w).is_empty());
    assert!(w.messages().is_empty());
    assert_eq!(block_on(w.store.turn(&run)).unwrap(), None);
    // The hosts lent to its page go with it; another conversation's stay.
    assert!(w.engine.origin_desk().lent(&w.conv).is_empty());
    assert_eq!(w.engine.origin_desk().lent(&other), ["a.org"]);
    let r = block_on(w.engine.restore(&w.conv));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
    assert!(block_on(w.store.conversation(&other)).unwrap().is_some());
}

#[test]
fn a_purge_forgets_what_the_engine_kept_in_memory_for_the_conversation() {
    let w = world();
    let other = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    for id in [&w.conv, &other] {
        w.engine
            .permits()
            .notes
            .insert(id.clone(), vec!["a note".into()]);
        w.engine
            .folders_known
            .lock()
            .unwrap()
            .insert(id.clone(), None);
    }
    block_on(w.engine.delete(&w.conv)).unwrap();
    w.clock.advance(DEFAULT_UNDO_WINDOW_MS);
    assert_eq!(
        block_on(w.engine.purge_due()).unwrap(),
        vec![w.conv.clone()]
    );

    let permits = w.engine.permits();
    assert!(!permits.notes.contains_key(&w.conv));
    assert!(
        permits.notes.contains_key(&other),
        "another conversation's stay"
    );
    drop(permits);
    let known = w.engine.folders_known.lock().unwrap();
    assert!(!known.contains_key(&w.conv));
    assert!(known.contains_key(&other));
}

#[test]
fn a_conversation_waiting_on_a_card_may_be_deleted_with_its_turn() {
    let w = waiting_world();
    let card = w.pending_card();
    block_on(w.engine.delete(&w.conv)).unwrap();
    assert!(
        block_on(w.store.turns_with_status(TurnStatus::Waiting))
            .unwrap()
            .is_empty()
    );
    let answer = crate::card::CardAnswer::Question {
        answers: vec![crate::card::QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }],
    };
    let r = block_on(w.engine.answer_card(&card.id, &answer));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");

    // Restored, it waits on its card as before.
    block_on(w.engine.restore(&w.conv)).unwrap();
    assert_eq!(w.conversation().state, NeedsYou);
    assert_eq!(w.pending_card().id, card.id);
}

#[test]
fn a_deletion_pending_at_a_stop_is_completed_at_the_next_start() {
    let w = world();
    w.provider.push_text("Hi.");
    w.send("Hello.");
    block_on(w.engine.delete(&w.conv)).unwrap();

    let engine = w.restarted();
    assert_eq!(block_on(engine.finish_deletions()).unwrap(), 1);
    assert!(deleted_ids(&w).is_empty());
    assert!(w.messages().is_empty());
    let r = block_on(engine.restore(&w.conv));
    assert!(matches!(r, Err(EngineError::NotFound { .. })), "{r:?}");
}

fn rename(w: &World, title: &str) -> Result<String, EngineError> {
    block_on(w.engine.rename_conversation(&w.conv, title)).map(|c| c.title)
}

#[test]
fn the_person_renames_by_the_rules_of_papote_rename_and_it_is_published() {
    let w = world();
    assert_eq!(
        rename(&w, "  Fix the runner  "),
        Ok("Fix the runner".into())
    );
    assert_eq!(w.conversation().title, "Fix the runner");
    let conv = w.conversation();
    let key = conv.id.to_string();
    let ops = w.sink.ops();
    let header = PatchOp::set(path!["conversations", key.as_str()], &conv);
    assert!(ops.contains(&(Topic::Conversations, header.clone())));
    assert!(ops.contains(&(Topic::Workspace(w.slug.clone()), header)));
    assert!(ops.contains(&(w.topic(), PatchOp::set(path!["conversation"], &conv))));
    // A title of exactly 60 characters is allowed; the same title changes nothing.
    let sixty = "y".repeat(60);
    assert_eq!(rename(&w, &sixty), Ok(sixty.clone()));
    let published = w.sink.ops().len();
    assert_eq!(rename(&w, &sixty), Ok(sixty));
    assert_eq!(w.sink.ops().len(), published);
}

#[test]
fn a_refused_title_changes_nothing() {
    let w = world();
    rename(&w, "Kept").unwrap();
    let published = w.sink.ops().len();
    let too_long = "z".repeat(61);
    for bad in ["", "  ", "a\nb", "'q'", "Stop.", too_long.as_str()] {
        let r = rename(&w, bad);
        assert!(matches!(r, Err(EngineError::Invalid(_))), "{bad:?}: {r:?}");
    }
    assert_eq!(w.conversation().title, "Kept");
    assert_eq!(w.sink.ops().len(), published);
    let ghost = ConversationId::parse("c_00000000000000000000000099").unwrap();
    let unknown = block_on(w.engine.rename_conversation(&ghost, "X"));
    assert!(
        matches!(unknown, Err(EngineError::NotFound { .. })),
        "{unknown:?}"
    );
}

#[test]
fn no_rename_while_a_turn_runs_or_a_card_waits() {
    let w = world();
    let _run = block_on(w.engine.send(&w.conv, "Hi.")).unwrap();
    conflict(rename(&w, "Nope"));
    let w = waiting_world();
    conflict(rename(&w, "Nope"));
}

#[test]
fn a_rename_as_the_turn_ends_waits_for_the_loop_to_let_go() {
    let w = world();
    w.provider.push_text("Done.");
    let run = w.send("Hi.");
    assert_eq!(w.conversation().state, YourTurn);
    let first_line = w.conversation().title;
    // The loop saved and published the turn's end but still holds the conversation (the
    // bell, what was handed to it): the person renames in that instant.
    let held = block_on(w.engine.hold_for_run(&w.conv, &run)).unwrap();
    let letting_go = async {
        assert_eq!(w.conversation().title, first_line, "the rename waits");
        drop(held);
    };
    let (renamed, ()) = both(
        w.engine.rename_conversation(&w.conv, "Fix the runner"),
        letting_go,
    );
    assert_eq!(renamed.unwrap().title, "Fix the runner");
    assert_eq!(w.conversation().title, "Fix the runner");

    // A loop whose turn still runs: refused at once, not waited for.
    let next = block_on(w.engine.send(&w.conv, "Again.")).unwrap();
    let _held = block_on(w.engine.hold_for_run(&w.conv, &next)).unwrap();
    conflict(rename(&w, "Nope"));
    assert_eq!(w.conversation().title, "Fix the runner");
}

#[test]
fn a_conversation_outside_any_workspace_may_be_renamed() {
    let w = world();
    let home = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let w = World { conv: home, ..w };
    assert_eq!(rename(&w, "Loose"), Ok("Loose".into()));
    assert_eq!(w.conversation().title, "Loose");
    let key = w.conv.to_string();
    let header = PatchOp::set(path!["conversations", key.as_str()], &w.conversation());
    assert!(w.sink.ops().contains(&(Topic::Conversations, header)));
}

#[test]
fn a_done_conversation_outside_any_workspace_may_be_moved() {
    let w = world();
    let home = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let w = World { conv: home, ..w };
    set(&w, Done).unwrap();
    let moved = block_on(w.engine.move_conversation(&w.conv, &w.slug)).unwrap();
    assert_eq!((moved.workspace, moved.state), (Some(w.slug.clone()), Done));
}
