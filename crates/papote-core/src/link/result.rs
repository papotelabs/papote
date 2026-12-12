//! Reading an outside server's `tools/call` result (wiki: External MCP servers › Calls and
//! results). Like a plugin's ([`crate::plugin::mcp::tool_outcome`]), with two differences that
//! follow from the server not being trusted: `_meta` is dropped whole (no card, no saved path,
//! no "locked" claim), and embedded resources, resource links and `structuredContent` are read
//! as text the model may use, never fetched.
//!
//! The text is not marked here: it is saved as the server sent it, and marked where a model is
//! given it ([`super::text::mark_link_output`]).

use crate::plugin::mcp::{ReturnedImage, capped_as};
use crate::plugin::plugin_text::one_line_within;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

/// Longest URI or name of a resource written in a result's line, in characters.
const MAX_RESOURCE_LABEL: usize = 500;

/// What a link's tool call gave. No card: an outside server cannot raise one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkOutcome {
    /// The content as text, joined, held to [`crate::plugin::mcp::MAX_TOOL_CONTENT_CHARS`].
    pub content: String,
    /// `isError`.
    pub is_error: bool,
    /// The `image` items, decoded but not yet checked: the engine holds them to its image
    /// limits, reading their type from the bytes. Never with a saved path.
    pub images: Vec<ReturnedImage>,
}

/// Reads a `tools/call` result of an outside server.
pub fn link_outcome(result: &Value) -> LinkOutcome {
    let items = result
        .get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut texts = Vec::new();
    let mut images = Vec::new();
    let mut has_text = false;
    for item in items {
        match item.get("type").and_then(Value::as_str) {
            Some("text") => {
                has_text = true;
                texts.push(
                    item.get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
            Some("image") => match decode(item.get("data")) {
                Some(bytes) => images.push(ReturnedImage { bytes, path: None }),
                None => texts
                    .push("[image content omitted: its data is missing or not base64]".to_owned()),
            },
            Some("resource") => texts.push(embedded(item.get("resource"))),
            Some("resource_link") => texts.push(format!(
                "[resource link, not fetched: {} {}]",
                label(item.get("name")),
                label(item.get("uri"))
            )),
            Some(kind) if is_plain_kind(kind) => texts.push(format!("[{kind} content omitted]")),
            _ => texts.push("[content omitted]".to_owned()),
        }
    }
    if !has_text && let Some(structured) = result.get("structuredContent").filter(|v| !v.is_null())
    {
        texts.push(structured.to_string());
    }
    LinkOutcome {
        content: capped_as(texts.join("\n"), "the MCP link's result"),
        is_error: result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        images,
    }
}

fn decode(data: Option<&Value>) -> Option<Vec<u8>> {
    STANDARD.decode(data?.as_str()?).ok()
}

/// An embedded resource: its text under a line naming its URI; a binary one named and omitted.
fn embedded(resource: Option<&Value>) -> String {
    let uri = label(resource.and_then(|r| r.get("uri")));
    match resource.and_then(|r| r.get("text")).and_then(Value::as_str) {
        Some(text) => format!("[resource {uri}]\n{text}"),
        None => format!("[resource {uri}: binary content omitted]"),
    }
}

/// A server's URI or name, on one line, cut, its brackets made parentheses so it cannot close
/// the line it is written in; `(none)` when missing.
fn label(value: Option<&Value>) -> String {
    let text = value.and_then(Value::as_str).unwrap_or_default();
    one_line_within(text, MAX_RESOURCE_LABEL)
        .map(|l| l.replace('[', "(").replace(']', ")"))
        .unwrap_or_else(|| "(none)".to_owned())
}

/// A content type worth naming: a short lowercase word (`audio`), not text a server chose to
/// write into the result.
fn is_plain_kind(kind: &str) -> bool {
    (1..=32).contains(&kind.len())
        && kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c == '_' || c == '-')
}

#[cfg(test)]
#[path = "result_tests.rs"]
mod tests;
