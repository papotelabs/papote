//! Results that came after their call was given up: the client closed the call's connection
//! (a timeout of its own, a broken socket) while Papote still ran it. Papote's record holds
//! the result, the agent's session an error: the result is kept here and handed to the agent
//! with the next call it gets an answer to, in the same segment, so it is not lost silently
//! and the agent does not run the call again.

use papote_core::outside::ToolAnswer;
use std::sync::Mutex;

/// The most results kept; past that the oldest goes.
const KEPT: usize = 8;

/// The most characters of one result kept, as in a resume note.
const TEXT_MAX: usize = 20_000;

/// A segment's late results, one line each, oldest first.
#[derive(Default)]
pub(crate) struct Late(Mutex<Vec<String>>);

impl Late {
    /// Keeps the result of call `call` of tool `name`, which no one waits for any more.
    pub fn keep(&self, name: &str, call: &str, answer: &ToolAnswer) {
        let kind = if answer.is_error { "error" } else { "result" };
        let images = match answer.images.len() {
            0 => String::new(),
            n => format!(" ({n} image(s) not kept)"),
        };
        let line = format!(
            "- {name} (call {call}): {kind}: {}{images}",
            cut(&answer.content)
        );
        let mut kept = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if kept.len() == KEPT {
            kept.remove(0);
        }
        kept.push(line);
    }

    /// The note that hands over what was kept, which is forgotten; `None` when nothing was.
    pub fn note(&self) -> Option<String> {
        let kept = std::mem::take(&mut *self.0.lock().unwrap_or_else(|p| p.into_inner()));
        if kept.is_empty() {
            return None;
        }
        Some(format!(
            "[Papote] These earlier tool calls finished after your client stopped waiting for \
             them. Do not run them again.\n{}",
            kept.join("\n")
        ))
    }
}

/// At most [`TEXT_MAX`] characters of `text`, saying so when cut.
fn cut(text: &str) -> String {
    match text.char_indices().nth(TEXT_MAX) {
        None => text.to_owned(),
        Some((end, _)) => format!("{}… (cut)", &text[..end]),
    }
}
