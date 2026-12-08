//! The bytes a model call carries for the images of its history: loaded for a model that reads
//! images, none for one that does not, and a line of text for an image whose bytes are gone.

use super::{World, world};
use crate::attachment::AttachmentInfo;
use crate::attachment::fixtures::png;
use crate::choice::ChoicePatch;
use crate::fakes::block_on;
use crate::message::Block;
use crate::provider::ModelRequest;
use serde_json::json;

/// Sends `text` with a 1280×720 PNG and drives the turn; the image and its bytes.
fn send_image(w: &World, text: &str) -> (AttachmentInfo, Vec<u8>) {
    let bytes = png(1280, 720);
    let info = block_on(w.engine.add_attachment(&w.conv, bytes.clone())).unwrap();
    w.provider.push_text("Seen.");
    let run = block_on(
        w.engine
            .send_with(&w.conv, text, std::slice::from_ref(&info.id)),
    )
    .unwrap()
    .into_turn()
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    (info, bytes)
}

fn send_text(w: &World, text: &str) -> ModelRequest {
    w.provider.push_text("Ok.");
    let run = block_on(w.engine.send(&w.conv, text)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    w.provider.requests().pop().unwrap()
}

#[test]
fn a_model_that_reads_images_gets_their_bytes_at_every_step() {
    let w = world();
    let (info, bytes) = send_image(&w, "What is it?");
    let first = &w.provider.requests()[0];
    assert_eq!(first.messages[0].blocks[0], Block::image(&info));
    assert_eq!(first.attachments.len(), 1);
    assert_eq!(first.attachments.get(&info.id), Some(&bytes));
    // A later turn resends it with the history.
    let later = send_text(&w, "And now?");
    assert_eq!(later.attachments.get(&info.id), Some(&bytes));
}

#[test]
fn a_model_that_reads_none_gets_the_block_without_bytes() {
    let w = world();
    let (info, _) = send_image(&w, "What is it?");
    let patch: ChoicePatch = serde_json::from_value(json!({ "model": "fake-small" })).unwrap();
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let request = send_text(&w, "And now?");
    assert_eq!(request.model, "fake-small");
    assert!(request.attachments.is_empty());
    // Its presentation names it ([`crate::attachment::not_sent`]); the record is whole.
    assert_eq!(request.messages[0].blocks[0], Block::image(&info));
}

#[test]
fn an_image_whose_bytes_are_gone_reaches_the_model_as_text() {
    let w = world();
    let (info, _) = send_image(&w, "What is it?");
    w.store.lose_attachment(&info.id);
    let request = send_text(&w, "And now?");
    assert!(request.attachments.is_empty());
    assert_eq!(
        request.messages[0].blocks[0],
        Block::Text {
            text: "[image 1280×720 PNG: unavailable]".into()
        }
    );
    // The record keeps the reference: only the request changed.
    assert_eq!(w.messages()[0].blocks[0], Block::image(&info));
}
