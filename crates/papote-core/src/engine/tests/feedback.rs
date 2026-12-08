//! The person's rating of a reply or of the conversation: set, edited, removed, refused where
//! it does not fit, allowed while a turn runs, and told to the agent at its next step.

use super::{World, world};
use crate::conversation::TurnStatus;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::feedback::{Feedback, Rating};
use crate::ids::{ConversationId, MessageId};
use crate::message::{Block, Role};
use crate::store::Store;
use crate::view::PatchOp;
use serde_json::Value;

/// A world with one finished turn; the id of the agent's reply.
fn rated_world() -> (World, MessageId) {
    let w = world();
    w.provider.push_text("Hello there.");
    w.send("Hi");
    let reply = w
        .messages()
        .into_iter()
        .find(|m| m.role == Role::Assistant)
        .unwrap()
        .id;
    (w, reply)
}

fn rate(w: &World, message: Option<&MessageId>, rating: Rating, comment: Option<&str>) -> Feedback {
    block_on(w.engine.set_feedback(&w.conv, message, rating, comment)).unwrap()
}

fn stored(w: &World) -> Vec<Feedback> {
    block_on(w.store.feedback(&w.conv)).unwrap()
}

/// Sends `text` and answers the last block of the request of its step: where the notes go.
fn next_note(w: &World, text: &str) -> String {
    w.provider.push_text("Ok.");
    w.send(text);
    let request = w.provider.requests().pop().unwrap();
    let Some(Block::Text { text }) = request.messages.last().unwrap().blocks.last() else {
        panic!("{request:?}")
    };
    text.clone()
}

/// The patches at `["feedback", key]`: the key and the value.
fn feedback_patches(w: &World) -> Vec<(String, Value)> {
    w.sink
        .ops()
        .into_iter()
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } => {
                let path = serde_json::to_value(&path).unwrap();
                (path[0] == "feedback").then(|| (path[1].as_str().unwrap().to_owned(), value))
            }
            PatchOp::Append { .. } => None,
        })
        .collect()
}

#[test]
fn a_reply_is_rated_edited_and_removed() {
    let (w, reply) = rated_world();
    let first = rate(&w, Some(&reply), Rating::Down, Some("  too vague \n"));
    assert_eq!(first.comment.as_deref(), Some("too vague"));
    assert_eq!(first.message.as_ref(), Some(&reply));
    assert_eq!(stored(&w), std::slice::from_ref(&first));
    let snapshot = block_on(w.engine.conversation_snapshot(&w.conv)).unwrap();
    assert_eq!(snapshot.feedback.get(&reply.to_string()), Some(&first));

    let edited = rate(&w, Some(&reply), Rating::Up, None);
    assert_eq!(edited.rating, Rating::Up);
    assert_eq!(edited.comment, None);
    assert_eq!(edited.created_at, first.created_at, "kept on an edit");
    assert!(edited.updated_at > first.updated_at);
    assert_eq!(
        stored(&w),
        std::slice::from_ref(&edited),
        "replaced, not added"
    );

    block_on(w.engine.remove_feedback(&w.conv, Some(&reply))).unwrap();
    assert!(stored(&w).is_empty());
    let patches = feedback_patches(&w);
    assert_eq!(patches.len(), 3, "{patches:?}");
    assert_eq!(patches[1].0, reply.to_string());
    assert_eq!(patches[1].1["rating"], "up");
    assert_eq!(patches[2].1, Value::Null);
    assert!(matches!(
        block_on(w.engine.remove_feedback(&w.conv, Some(&reply))),
        Err(EngineError::NotFound { .. })
    ));
}

#[test]
fn the_whole_conversation_is_rated_apart_from_its_replies() {
    let (w, reply) = rated_world();
    rate(&w, None, Rating::Up, Some("Great"));
    rate(&w, Some(&reply), Rating::Down, None);
    assert_eq!(stored(&w).len(), 2);
    let snapshot = block_on(w.engine.conversation_snapshot(&w.conv)).unwrap();
    assert_eq!(snapshot.feedback["conversation"].rating, Rating::Up);
    assert_eq!(snapshot.feedback[&reply.to_string()].rating, Rating::Down);
    block_on(w.engine.remove_feedback(&w.conv, None)).unwrap();
    assert_eq!(stored(&w).len(), 1);
    assert!(
        feedback_patches(&w)
            .iter()
            .any(|(k, v)| k == "conversation" && v.is_null())
    );
}

#[test]
fn a_blank_comment_is_dropped_and_a_long_one_refused() {
    let (w, reply) = rated_world();
    assert_eq!(
        rate(&w, Some(&reply), Rating::Up, Some(" \n ")).comment,
        None
    );
    let long = "x".repeat(2_001);
    assert!(matches!(
        block_on(
            w.engine
                .set_feedback(&w.conv, Some(&reply), Rating::Down, Some(&long))
        ),
        Err(EngineError::Invalid(_))
    ));
    assert_eq!(
        stored(&w)[0].rating,
        Rating::Up,
        "the refusal changed nothing"
    );
    let limit = "x".repeat(2_000);
    rate(&w, Some(&reply), Rating::Up, Some(&limit));
}

#[test]
fn only_an_assistant_message_of_the_conversation_can_be_rated() {
    let (w, _) = rated_world();
    for m in w.messages().iter().filter(|m| m.role != Role::Assistant) {
        let refused = block_on(
            w.engine
                .set_feedback(&w.conv, Some(&m.id), Rating::Up, None),
        );
        assert!(
            matches!(refused, Err(EngineError::Invalid(_))),
            "{refused:?}"
        );
    }
    let ghost = MessageId::parse("m_01J00000000000000000000000").unwrap();
    assert!(matches!(
        block_on(
            w.engine
                .set_feedback(&w.conv, Some(&ghost), Rating::Up, None)
        ),
        Err(EngineError::NotFound { .. })
    ));
    let unknown = ConversationId::parse("c_01J00000000000000000000000").unwrap();
    assert!(matches!(
        block_on(w.engine.set_feedback(&unknown, None, Rating::Up, None)),
        Err(EngineError::NotFound { .. })
    ));
    assert!(stored(&w).is_empty());
}

#[test]
fn a_conversation_pending_deletion_cannot_be_rated() {
    let (w, _) = rated_world();
    block_on(w.engine.delete(&w.conv)).unwrap();
    assert!(matches!(
        block_on(w.engine.set_feedback(&w.conv, None, Rating::Up, None)),
        Err(EngineError::NotFound { .. })
    ));
}

#[test]
fn a_rating_is_allowed_while_a_turn_runs_and_the_header_is_untouched() {
    let (w, reply) = rated_world();
    let run = block_on(w.engine.send(&w.conv, "Again")).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Running);
    let header = w.conversation();
    rate(&w, Some(&reply), Rating::Up, Some("nice"));
    rate(&w, None, Rating::Down, None);
    assert_eq!(w.conversation(), header, "the header is not rewritten");
    // The turn goes on, and its next request carries both notes.
    w.provider.push_text("Sure.");
    block_on(w.engine.drive(&run)).unwrap();
    let request = w.provider.requests().pop().unwrap();
    let text = format!("{:?}", request.messages.last().unwrap().blocks);
    assert!(text.contains("the person rated your reply"), "{text}");
    assert!(
        text.contains("the person rated this whole conversation"),
        "{text}"
    );
    assert_eq!(stored(&w).len(), 2);
}

#[test]
fn the_next_step_is_told_once_of_a_new_rating_then_of_an_edit() {
    let (w, reply) = rated_world();
    rate(&w, Some(&reply), Rating::Down, Some("too\nvague"));
    assert_eq!(
        next_note(&w, "Go on"),
        format!(
            "[Papote: the person rated your reply {reply} (\"Hello there.\") thumbs down. \
             Their comment: too vague]"
        )
    );
    // Sent once.
    assert_eq!(next_note(&w, "More"), "More");
    // The same rating again changes nothing and says nothing.
    let before = stored(&w);
    rate(&w, Some(&reply), Rating::Down, Some(" too\nvague "));
    assert_eq!(stored(&w), before);
    assert_eq!(next_note(&w, "Again"), "Again");
    // An edit is worded as one.
    rate(&w, Some(&reply), Rating::Up, None);
    assert_eq!(
        next_note(&w, "Now"),
        format!(
            "[Papote: the person changed their rating of your reply {reply} \
             (\"Hello there.\") thumbs up.]"
        )
    );
}

#[test]
fn the_conversation_rating_and_removals_are_told_to_the_agent() {
    let (w, reply) = rated_world();
    rate(&w, None, Rating::Up, Some("Great"));
    assert_eq!(
        next_note(&w, "Next"),
        "[Papote: the person rated this whole conversation thumbs up. Their comment: Great]"
    );
    rate(&w, Some(&reply), Rating::Down, None);
    let _ = next_note(&w, "Then");
    block_on(w.engine.remove_feedback(&w.conv, Some(&reply))).unwrap();
    block_on(w.engine.remove_feedback(&w.conv, None)).unwrap();
    assert_eq!(
        next_note(&w, "Last"),
        format!(
            "[Papote: the person removed their rating of your reply {reply} (\"Hello there.\").]\n\
             [Papote: the person removed their rating of this whole conversation.]"
        )
    );
}
