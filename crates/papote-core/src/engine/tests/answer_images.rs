//! Images in the answer to a `question` card: checked as a message's are, then given to the
//! model with the tool result, the text naming the question each belongs to.

use super::{World, ask_input, world};
use crate::attachment::AttachmentStore;
use crate::attachment::fixtures::png;
use crate::card::{CardAnswer, CardOutcome, QuestionAnswer};
use crate::choice::ChoicePatch;
use crate::engine::EngineError;
use crate::fakes::{BytesFault, block_on};
use crate::ids::AttachmentId;
use crate::message::{Block, ToolImage};
use serde_json::json;

fn upload(w: &World) -> AttachmentId {
    block_on(w.engine.add_attachment(&w.conv, png(640, 480)))
        .unwrap()
        .id
}

fn answer_with(attachments: Vec<AttachmentId>) -> CardAnswer {
    CardAnswer::Question {
        answers: vec![QuestionAnswer {
            index: 0,
            selected: vec!["SQLite".into()],
            other: None,
            notes: None,
            dismissed: false,
            attachments,
        }],
    }
}

/// A turn that asks, left waiting on its card.
fn asking() -> World {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.provider.push_text("Seen.");
    w.send("Pick a database.");
    w
}

fn result_of(w: &World) -> (String, Vec<ToolImage>) {
    let request = w.provider.requests().pop().unwrap();
    match request.messages.last().unwrap().blocks.first().unwrap() {
        Block::ToolResult {
            content, images, ..
        } => (content.clone(), images.clone()),
        other => panic!("not a tool result: {other:?}"),
    }
}

#[test]
fn an_answers_image_reaches_the_model_inside_the_result() {
    let w = asking();
    let id = upload(&w);
    let card = w.pending_card();
    let run = block_on(
        w.engine
            .answer_card(&card.id, &answer_with(vec![id.clone()])),
    )
    .unwrap()
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    let (content, images) = result_of(&w);
    assert_eq!(
        content,
        "Database: SQLite\n\
         Attached to Database: image 1 of this result (image 640×480 PNG)"
    );
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].attachment, id);
    let request = w.provider.requests().pop().unwrap();
    assert_eq!(request.attachments.get(&id), Some(&png(640, 480)));
    // Tied to the tool message in the result's commit, and saved in the card's outcome.
    let kept = block_on(w.store.attachment(&id)).unwrap().unwrap();
    assert_eq!(kept.message.as_ref(), Some(&w.messages()[2].id));
    let card = w.cards().into_iter().next().unwrap();
    let Some(CardOutcome::Question(o)) = card.outcome else {
        panic!("no question outcome");
    };
    assert_eq!(o.answers[0].attachments, vec![id]);
}

#[test]
fn a_model_that_reads_no_image_is_told_one_was_attached() {
    let w = asking();
    let patch: ChoicePatch = serde_json::from_value(json!({ "model": "fake-small" })).unwrap();
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let id = upload(&w);
    let card = w.pending_card();
    let run = block_on(w.engine.answer_card(&card.id, &answer_with(vec![id])))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let (content, images) = result_of(&w);
    assert!(images.is_empty());
    assert!(
        content.contains("Attached to Database: image 1"),
        "{content}"
    );
    assert!(content.contains("not sent, this model cannot read images"));
}

#[test]
fn an_image_that_cannot_go_with_the_answer_refuses_it_and_the_card_stays_pending() {
    let w = asking();
    let card = w.pending_card();
    let refused = |attachments| {
        let r = block_on(w.engine.answer_card(&card.id, &answer_with(attachments)));
        match r {
            Err(EngineError::Invalid(m)) => m,
            other => panic!("expected Invalid, got {other:?}"),
        }
    };
    let id = upload(&w);
    assert!(refused(vec![id.clone(), id.clone()]).contains("twice"));
    let unknown = AttachmentId::parse(&format!("a_{:026}", 999)).unwrap();
    assert!(refused(vec![unknown]).contains("not found"));
    // More than a message takes (8).
    let nine: Vec<_> = (0..9).map(|_| upload(&w)).collect();
    assert!(refused(nine).contains("over the limit of 8"));
    assert!(w.pending_card().id == card.id);
}

#[test]
fn an_image_whose_bytes_cannot_be_read_is_named_not_queued() {
    let w = asking();
    let (bad, good) = (upload(&w), upload(&w));
    w.store.fault_bytes(&bad, BytesFault::Fail);
    let card = w.pending_card();
    let run = block_on(
        w.engine
            .answer_card(&card.id, &answer_with(vec![bad.clone(), good.clone()])),
    )
    .unwrap()
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let (content, images) = result_of(&w);
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].attachment, good);
    assert!(
        content.contains(&format!("attachment {bad} could not be read: ")),
        "{content}"
    );
    assert!(content.contains("image 1 of this result"), "{content}");
}

#[test]
fn an_image_removed_before_the_commit_is_named_and_the_result_is_saved() {
    let w = asking();
    let (gone, kept) = (upload(&w), upload(&w));
    // Readable at the lookup, removed right after it.
    w.store.fault_bytes(&gone, BytesFault::VanishAfter);
    let card = w.pending_card();
    let run = block_on(
        w.engine
            .answer_card(&card.id, &answer_with(vec![gone.clone(), kept.clone()])),
    )
    .unwrap()
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let (content, images) = result_of(&w);
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].attachment, kept);
    assert!(
        content.contains("[image 640×480 PNG: unavailable]"),
        "{content}"
    );
    let saved = block_on(w.store.attachment(&kept)).unwrap().unwrap();
    assert_eq!(saved.message.as_ref(), Some(&w.messages()[2].id));
}

#[test]
fn an_image_gone_before_the_result_is_named_not_dropped() {
    let w = asking();
    let id = upload(&w);
    let card = w.pending_card();
    let run = block_on(
        w.engine
            .answer_card(&card.id, &answer_with(vec![id.clone()])),
    )
    .unwrap()
    .unwrap();
    assert!(block_on(w.store.remove_unsent_attachment(&id)).unwrap());
    block_on(w.engine.drive(&run)).unwrap();
    let (content, images) = result_of(&w);
    assert!(images.is_empty());
    assert!(
        content.contains(&format!(
            "Attached to Database: attachment {id} is no longer available"
        )),
        "{content}"
    );
}
