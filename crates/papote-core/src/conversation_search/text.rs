//! What of a message the search reads: what the person reads as conversation text.

use crate::message::{Block, Message, Role};

/// The most characters of one message that are searched; a longer one is searched up to there.
pub const TEXT_MAX_CHARS: usize = 100_000;

/// The text of `message` that the search reads, or `None` when it has none: the Markdown of a
/// person's or an agent's message, its text blocks joined by a blank line, cut to
/// [`TEXT_MAX_CHARS`]. Never a tool call, a tool result, reasoning, an image or a file, and
/// never the marker lines Papote wraps around a message another conversation's agent sent
/// ([`crate::send_message::title_source`]). A message still streaming has no text in the store
/// yet, so it is found once it ends.
pub fn searchable(message: &Message) -> Option<String> {
    if message.role == Role::Tool {
        return None;
    }
    let mut out = String::new();
    for block in &message.blocks {
        let Block::Text { text } = block else {
            continue;
        };
        let text = match message.role {
            Role::User => crate::send_message::title_source(text),
            _ => text.as_str(),
        }
        .trim();
        if text.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(text);
    }
    if out.is_empty() {
        return None;
    }
    if let Some((cut, _)) = out.char_indices().nth(TEXT_MAX_CHARS) {
        out.truncate(cut);
    }
    Some(out)
}
