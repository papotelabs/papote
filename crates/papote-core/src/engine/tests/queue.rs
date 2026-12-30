//! The person's queued messages in Papote's own loop: sent while a turn runs or waits, read
//! before the next step (after the last tool results), taken back, and what a stop, a restart
//! or the person's next send does with those still waiting.

use super::{World, ask_input, both, world};
use crate::attachment::AttachmentStore;
use crate::attachment::fixtures::png;
use crate::card::{CardAnswer, QuestionAnswer};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::{EngineError, Sent};
use crate::fakes::{Script, block_on};
use crate::ids::{MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::path;
use crate::provider::ProviderEvent;
use crate::store::{ChangeSet, Store};
use crate::time::Clock;
use crate::view::PatchOp;

fn queued(sent: Result<Sent, EngineError>) -> MessageId {
    match sent {
        Ok(Sent::Queued(id)) => id,
        other => panic!("not queued: {other:?}"),
    }
}

fn queue(w: &World, text: &str) -> MessageId {
    queued(block_on(w.engine.send_with(&w.conv, text, &[])))
}

fn text_of(m: &Message) -> String {
    m.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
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

/// A turn waiting on a question: its run.
fn waiting_on_a_question(w: &World) -> RunId {
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick a database.")
}

/// Whether `null` was published at `["messages", id]`.
fn left(w: &World, id: &MessageId) -> bool {
    w.sink.ops().into_iter().any(|(_, op)| {
        matches!(op, PatchOp::Set { ref path, ref value }
            if *path == path!["messages", id.to_string()] && value.is_null())
    })
}

#[test]
fn a_message_sent_while_a_card_waits_is_read_after_the_results_before_the_next_step() {
    let w = world();
    let run = waiting_on_a_question(&w);
    let card = w.pending_card();
    let id = queue(&w, "It is for the tests");
    let saved = w.messages().into_iter().find(|m| m.id == id).unwrap();
    assert_eq!(
        (saved.role, saved.status, &saved.turn_id),
        (Role::User, MessageStatus::Queued, &run)
    );
    let shown = w.sink.ops().into_iter().any(|(_, op)| {
        matches!(op, PatchOp::Set { ref path, ref value }
            if *path == path!["messages", id.to_string()] && value["status"] == "queued")
    });
    assert!(shown, "the queued message is published");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);

    w.provider.push_text("SQLite then.");
    let resumed = block_on(w.engine.answer_card(&card.id, &sqlite()))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();

    // The model got it after the question's result, as the person's words.
    let req = &w.provider.requests()[1];
    let roles: Vec<Role> = req.messages.iter().map(|m| m.role).collect();
    assert_eq!(roles, [Role::User, Role::Assistant, Role::Tool, Role::User]);
    assert_eq!(text_of(&req.messages[3]), "It is for the tests");
    // The record has it there too, read, under a new id; the queued one left.
    let msgs = w.messages();
    assert!(msgs.iter().all(|m| m.id != id));
    let roles: Vec<Role> = msgs.iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [
            Role::User,
            Role::Assistant,
            Role::Tool,
            Role::User,
            Role::Assistant
        ]
    );
    assert_eq!(msgs[3].status, MessageStatus::Complete);
    assert_eq!(msgs[3].turn_id, run);
    assert_eq!(text_of(&msgs[3]), "It is for the tests");
    assert!(left(&w, &id), "null at the queued id");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().message_count, 5);
    // Read: it can no longer be taken back.
    assert!(matches!(
        block_on(w.engine.unqueue(&w.conv, &id)),
        Err(EngineError::Conflict(_))
    ));
}

#[test]
fn a_message_queued_while_the_model_answers_keeps_the_turn_going() {
    let w = world();
    w.provider.push(Script::Paused(vec![
        Ok(ProviderEvent::TextDelta("Fixed.".into())),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ]));
    w.provider.push_text("Tests pass too.");
    let run = block_on(w.engine.send(&w.conv, "Fix the build")).unwrap();
    let (driven, sent) = both(
        w.engine.drive(&run),
        w.engine.send_with(&w.conv, "Run the tests too", &[]),
    );
    driven.unwrap();
    let id = queued(sent);
    // One turn of two steps: the answer that would have ended it, then the message read.
    let turn = w.turn(&run);
    assert_eq!((turn.status, turn.steps), (TurnStatus::Completed, 2));
    let req = &w.provider.requests()[1];
    let last = req.messages.last().unwrap();
    assert_eq!(
        (last.role, text_of(last)),
        (Role::User, "Run the tests too".into())
    );
    let msgs = w.messages();
    let said: Vec<String> = msgs.iter().map(text_of).collect();
    assert_eq!(
        said,
        [
            "Fix the build",
            "Fixed.",
            "Run the tests too",
            "Tests pass too."
        ]
    );
    assert!(msgs.iter().all(|m| m.turn_id == run && m.id != id));
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn stop_with_a_message_queued_starts_a_turn_that_reads_it() {
    let w = world();
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "A long st".into(),
        ))]));
    w.provider.push_text("A short one.");
    let run = block_on(w.engine.send(&w.conv, "Tell me a story")).unwrap();
    let (driven, stopped) = both(w.engine.drive(&run), async {
        let sent = w.engine.send_with(&w.conv, "Make it short", &[]).await;
        (queued(sent), w.engine.stop(&w.conv).await)
    });
    driven.unwrap();
    let (id, stopped) = stopped;
    assert_eq!(stopped.unwrap(), Some(run.clone()));
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    // The loop let go and drove the next turn, which read the message first.
    let msgs = w.messages();
    assert_eq!(msgs.len(), 4);
    let next = msgs[2].turn_id.clone();
    assert_ne!(next, run);
    assert_eq!(
        (msgs[2].role, msgs[2].status, text_of(&msgs[2])),
        (Role::User, MessageStatus::Complete, "Make it short".into())
    );
    assert!(msgs.iter().all(|m| m.id != id));
    assert_eq!(w.turn(&next).status, TurnStatus::Completed);
    let req = &w.provider.requests()[1];
    let said: Vec<String> = req.messages.iter().map(text_of).collect();
    assert_eq!(
        said,
        ["Tell me a story", "Make it short"],
        "the stopped text is not sent"
    );
}

#[test]
fn stop_of_a_turn_waiting_on_a_card_lets_the_queued_messages_start_the_next() {
    let w = world();
    let run = waiting_on_a_question(&w);
    queue(&w, "Forget it");
    queue(&w, "Use files instead");
    assert_eq!(block_on(w.engine.stop(&w.conv)).unwrap(), Some(run.clone()));
    // What the server does after a stop.
    w.provider.push_text("Files it is.");
    let next = block_on(w.engine.continue_with_queued(&w.conv, &run))
        .unwrap()
        .unwrap();
    assert_eq!(
        block_on(w.engine.continue_with_queued(&w.conv, &run)).unwrap(),
        None,
        "nothing left to start"
    );
    block_on(w.engine.drive(&next)).unwrap();
    let read: Vec<String> = w
        .messages()
        .iter()
        .filter(|m| m.turn_id == next && m.role == Role::User)
        .map(text_of)
        .collect();
    assert_eq!(
        read,
        ["Forget it", "Use files instead"],
        "in the order sent"
    );
    assert_eq!(w.turn(&next).status, TurnStatus::Completed);
}

#[test]
fn a_queued_message_taken_back_leaves_with_its_images_unsent_again() {
    let w = world();
    let run = waiting_on_a_question(&w);
    let card = w.pending_card();
    let image = block_on(w.engine.add_attachment(&w.conv, png(4, 4))).unwrap();
    let id = queued(block_on(w.engine.send_with(
        &w.conv,
        "Look",
        std::slice::from_ref(&image.id),
    )));
    let tied = block_on(w.store.attachment(&image.id)).unwrap().unwrap();
    assert_eq!(tied.message.as_ref(), Some(&id));

    block_on(w.engine.unqueue(&w.conv, &id)).unwrap();
    assert!(w.messages().iter().all(|m| m.id != id));
    assert!(left(&w, &id));
    let free = block_on(w.store.attachment(&image.id)).unwrap().unwrap();
    assert_eq!(free.message, None, "it can be sent again");
    assert_eq!(
        w.conversation().message_count,
        2,
        "the question and its call"
    );
    assert!(matches!(
        block_on(w.engine.unqueue(&w.conv, &id)),
        Err(EngineError::Conflict(_))
    ));

    // The turn goes on without it.
    w.provider.push_text("SQLite then.");
    let resumed = block_on(w.engine.answer_card(&card.id, &sqlite()))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();
    let sent = serde_json::to_string(&w.provider.requests()[1].messages).unwrap();
    assert!(!sent.contains("Look"), "{sent}");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn messages_left_queued_are_read_first_by_the_next_send_or_alone() {
    let w = world();
    let run = waiting_on_a_question(&w);
    queue(&w, "One");
    // Stopped with no one to start the next turn (as `conversation.stop` alone does).
    block_on(w.engine.stop(&w.conv)).unwrap();
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
    // A restart keeps it: it is a row like any other.
    let restarted = w.restarted();
    block_on(restarted.recover()).unwrap();
    assert!(
        w.messages()
            .iter()
            .any(|m| m.status == MessageStatus::Queued && m.turn_id == run)
    );

    w.provider.push_text("Both read.");
    let next = block_on(restarted.send(&w.conv, "Two")).unwrap();
    block_on(restarted.drive(&next)).unwrap();
    let read: Vec<String> = w
        .messages()
        .iter()
        .filter(|m| m.turn_id == next && m.role == Role::User)
        .map(text_of)
        .collect();
    assert_eq!(read, ["One", "Two"]);

    // On the person's turn, the queued ones alone can start a turn.
    assert!(matches!(
        block_on(restarted.send_queued(&w.conv)),
        Err(EngineError::Conflict(_))
    ));
    waiting_on_a_question(&w);
    queue(&w, "Three");
    block_on(w.engine.stop(&w.conv)).unwrap();
    w.provider.push_text("Read.");
    let alone = block_on(w.engine.send_queued(&w.conv)).unwrap();
    block_on(w.engine.drive(&alone)).unwrap();
    let last_user = w
        .messages()
        .into_iter()
        .rfind(|m| m.role == Role::User)
        .unwrap();
    assert_eq!(
        (last_user.turn_id.clone(), text_of(&last_user)),
        (alone, "Three".into())
    );
}

#[test]
fn a_message_that_slipped_in_as_the_turn_completed_starts_the_next() {
    let w = world();
    w.provider.push_text("Done.");
    let run = w.send("Hello");
    // Saved queued in that turn just as its loop completed it.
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
    block_on(w.store.commit(ChangeSet {
        messages: vec![late],
        ..Default::default()
    }))
    .unwrap();
    w.provider.push_text("Sure.");
    // The loop's last look, once it let go of the conversation.
    block_on(w.engine.drive(&run)).unwrap();
    let msgs = w.messages();
    let said: Vec<String> = msgs.iter().map(text_of).collect();
    assert_eq!(said, ["Hello", "Done.", "One more", "Sure."]);
    assert_ne!(msgs[2].turn_id, run);
    assert_eq!(w.turn(&msgs[2].turn_id).status, TurnStatus::Completed);
}

#[test]
fn a_queued_message_is_in_no_export_until_read() {
    let w = world();
    waiting_on_a_question(&w);
    queue(&w, "Not yet read");
    let doc = block_on(w.engine.export_conversation(&w.conv, "test")).unwrap();
    let text = serde_json::to_string(&doc).unwrap();
    assert!(!text.contains("Not yet read"), "{text}");
}
