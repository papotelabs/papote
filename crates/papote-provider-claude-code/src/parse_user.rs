//! `user` lines of `claude -p --output-format stream-json`: the results `claude` made itself
//! for calls that never reached Papote, and (`--replay-user-messages`) the echo of each user
//! line it read from stdin, at the point it read it. A child of [`super`], whose parser keeps
//! the count of echoes.

use super::{Parsed, Parser, str_at};
use serde_json::Value;

impl Parser {
    /// What a `user` line says. The first echo is the prompt's; each later one, a message the
    /// person queued ([`Parsed::UserRead`]).
    pub(super) fn user(&mut self, v: &Value) -> Vec<Parsed> {
        let results: Vec<Parsed> = v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| str_at(b, "type") == "tool_result")
            .map(|b| Parsed::AgentResult {
                call_id: str_at(b, "tool_use_id").to_owned(),
                content: result_text(&b["content"]),
                is_error: b["is_error"].as_bool().unwrap_or(false),
            })
            .collect();
        if !results.is_empty() || !is_echo(v) {
            return results;
        }
        self.echoes += 1;
        if self.echoes == 1 {
            Vec::new()
        } else {
            vec![Parsed::UserRead]
        }
    }
}

/// Whether a `user` line holding no tool result is the echo of a line of stdin: the person's
/// text or images. A line `claude` made itself (`isSynthetic`, `isMeta`) is not.
fn is_echo(v: &Value) -> bool {
    if v["isSynthetic"] == Value::Bool(true) || v["isMeta"] == Value::Bool(true) {
        return false;
    }
    match &v["message"]["content"] {
        Value::String(text) => !text.is_empty(),
        Value::Array(blocks) => blocks
            .iter()
            .any(|b| matches!(str_at(b, "type"), "text" | "image")),
        _ => false,
    }
}

/// A tool result's content: a string, or text blocks joined.
fn result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}
