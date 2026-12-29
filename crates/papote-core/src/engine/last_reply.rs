//! The text of a conversation's last finished reply, what a nested call and a wait hand back.

use crate::message::{Block, Message, MessageStatus, Role};

/// The text blocks of the last complete assistant message of `messages`, joined by blank
/// lines; `None` when there is no such message.
pub(super) fn last_reply_text(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Assistant && m.status == MessageStatus::Complete)
        .map(|m| {
            m.blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        })
}
