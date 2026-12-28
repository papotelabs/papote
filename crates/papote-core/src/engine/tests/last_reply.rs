//! `last_reply_text`: what a nested call and a wait hand back of a conversation's last reply.

use super::world;
use crate::engine::last_reply::last_reply_text;
use crate::message::{Block, MessageStatus, Role};

#[test]
fn the_last_complete_assistant_message_gives_its_text() {
    let w = world();
    w.provider.push_text("Hello.");
    w.send("Hi.");

    assert_eq!(last_reply_text(&w.messages()).as_deref(), Some("Hello."));
}

#[test]
fn the_text_blocks_of_the_reply_are_joined_by_blank_lines_and_other_blocks_left_out() {
    let w = world();
    w.provider.push_text("Hello.");
    w.send("Hi.");
    let mut messages = w.messages();
    let reply = messages
        .iter_mut()
        .find(|m| m.role == Role::Assistant)
        .expect("a reply");
    reply.blocks.push(Block::Text {
        text: "Bye.".into(),
    });

    assert_eq!(
        last_reply_text(&messages).as_deref(),
        Some("Hello.\n\nBye.")
    );
}

#[test]
fn an_unfinished_reply_or_none_at_all_gives_nothing() {
    let w = world();
    w.provider.push_text("Hello.");
    w.send("Hi.");
    let mut messages = w.messages();
    for m in messages.iter_mut().filter(|m| m.role == Role::Assistant) {
        m.status = MessageStatus::Streaming;
    }

    assert_eq!(last_reply_text(&messages), None);
    assert_eq!(last_reply_text(&[]), None);
}
