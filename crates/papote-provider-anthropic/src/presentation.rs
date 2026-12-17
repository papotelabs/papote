//! Presentation: the neutral request as a Messages API body.
//!
//! Beyond the history and the tools it asks for two things Claude Code does by itself:
//! - **Thinking**, `thinking: {type: "adaptive", display: "summarized"}`, for a model the
//!   catalog says thinks adaptively, so its reasoning streams as `thinking_delta`s (a model
//!   that is not asked does not think, and a recent one omits its reasoning unless
//!   `summarized` is asked).
//! - **Prompt caching**: `cache_control` marks on the system prompt and on the last block of
//!   the last two user turns. The next call reads everything up to a mark from the cache at a
//!   tenth of the input price; the earlier turn's mark keeps a hit when one turn adds more
//!   than the API's twenty-block look-back. Three marks; the API allows four.

use crate::models::Catalog;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::file::attached_text;
use papote_core::attachment::{ImageMime, not_sent};
use papote_core::ids::AttachmentId;
use papote_core::message::{Block, Message, Role, ToolImage};
use papote_core::provider::{ModelRequest, Presentation, ProviderError};
use papote_core::tools::wire_name;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Builds `POST /v1/messages` bodies, streaming. Reads the catalog it shares with the
/// provider to know which model thinks; no IO.
#[derive(Clone, Default)]
pub struct AnthropicPresentation {
    catalog: Arc<Catalog>,
}

impl AnthropicPresentation {
    /// Reads `catalog` for each model's capabilities.
    pub fn new(catalog: Arc<Catalog>) -> Self {
        Self { catalog }
    }
}

impl std::fmt::Debug for AnthropicPresentation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AnthropicPresentation")
    }
}

impl Presentation for AnthropicPresentation {
    fn present(&self, request: &ModelRequest) -> Result<Value, ProviderError> {
        let mut messages: Vec<(&'static str, Vec<Value>)> = Vec::new();
        for msg in &request.messages {
            let (role, content) = blocks(msg, &request.attachments);
            if content.is_empty() {
                continue;
            }
            // The API merges consecutive turns of one role; doing it here keeps tool results
            // (several, for calls made in parallel) and a following user text in one user
            // turn, results first.
            match messages.last_mut() {
                Some((last, items)) if *last == role => items.extend(content),
                _ => messages.push((role, content)),
            }
        }
        mark_user_turns(&mut messages);
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.input_schema }))
            .collect();
        let mut body = json!({
            "model": request.model,
            "max_tokens": request.max_tokens,
            "stream": true,
            "messages": messages
                .into_iter()
                .map(|(role, content)| json!({ "role": role, "content": content }))
                .collect::<Vec<_>>(),
        });
        // The API refuses an empty text block: no system then.
        if !request.system.is_empty() {
            body["system"] = json!([{
                "type": "text", "text": request.system, "cache_control": cache_mark(),
            }]);
        }
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools);
        }
        if self.catalog.adaptive_thinking(&request.model) {
            body["thinking"] = json!({ "type": "adaptive", "display": "summarized" });
        }
        // Messages API: `output_config.effort` (low, medium, high, xhigh, max); absent, the
        // model's default. Papote's four levels map to the same names.
        if let Some(effort) = request.effort {
            body["output_config"] = json!({ "effort": effort.as_str() });
        }
        Ok(body)
    }
}

/// A prompt-cache breakpoint, kept five minutes (cache writes are priced at 1.25× input).
fn cache_mark() -> Value {
    json!({ "type": "ephemeral" })
}

/// Marks the last block that can carry a mark (not reasoning) of the last two user turns.
fn mark_user_turns(messages: &mut [(&'static str, Vec<Value>)]) {
    let users = messages
        .iter_mut()
        .rev()
        .filter(|(role, _)| *role == "user")
        .take(2);
    for (_, content) in users {
        let markable = content.iter_mut().rev().find(|b| {
            matches!(
                b.get("type").and_then(Value::as_str),
                Some("text" | "image" | "tool_use" | "tool_result")
            )
        });
        if let Some(Value::Object(block)) = markable {
            block.insert("cache_control".into(), cache_mark());
        }
    }
}

/// The content of `msg`, in its blocks' order: a sent message holds its images before its
/// text, the order the API advises.
fn blocks(msg: &Message, images: &BTreeMap<AttachmentId, Vec<u8>>) -> (&'static str, Vec<Value>) {
    let role = match msg.role {
        Role::Assistant => "assistant",
        Role::User | Role::Tool => "user",
    };
    let content = msg
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } if text.is_empty() => None,
            Block::Text { text } => Some(json!({ "type": "text", "text": text })),
            // Reasoning without its signature cannot be sent back; it is dropped.
            Block::Thinking {
                signature: None, ..
            } => None,
            Block::Thinking {
                text,
                signature: Some(sig),
            } => Some(json!({ "type": "thinking", "thinking": text, "signature": sig })),
            Block::RedactedThinking { data } => {
                Some(json!({ "type": "redacted_thinking", "data": data }))
            }
            Block::ToolCall {
                id, name, input, ..
            } => Some(
                json!({ "type": "tool_use", "id": id.0, "name": wire_name(name), "input": input }),
            ),
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                images: shots,
                ..
            } => Some(json!({
                "type": "tool_result", "tool_use_id": tool_call_id.0,
                "content": result_content(content, shots, images), "is_error": is_error,
            })),
            Block::Image {
                attachment,
                mime,
                width,
                height,
                ..
            } => Some(image(attachment, *mime, images).unwrap_or_else(
                // No bytes: the engine loads none for a model that reads no image.
                || json!({ "type": "text", "text": not_sent(*mime, *width, *height) }),
            )),
            // Never inlined: the model is told where it is placed, and reads it with a tool.
            Block::File {
                name, path, size, ..
            } => Some(json!({ "type": "text", "text": attached_text(name, *size, path) })),
        })
        .collect();
    (role, content)
}

/// A `tool_result`'s `content`: its text alone as a string, as before tools returned images;
/// with images, a list of its text and an `image` block for each (the API takes `text` and
/// `image` blocks there).
fn result_content(
    content: &str,
    shots: &[ToolImage],
    images: &BTreeMap<AttachmentId, Vec<u8>>,
) -> Value {
    if shots.is_empty() {
        return Value::String(content.to_owned());
    }
    let mut parts = Vec::with_capacity(shots.len() + 1);
    // The API refuses an empty text block.
    if !content.is_empty() {
        parts.push(json!({ "type": "text", "text": content }));
    }
    for shot in shots {
        parts.push(
            image(&shot.attachment, shot.mime, images)
                .unwrap_or_else(|| json!({ "type": "text", "text": shot.not_sent(None) })),
        );
    }
    Value::Array(parts)
}

/// The base64 `image` block of `attachment`; `None` when the request holds no bytes for it.
fn image(
    attachment: &AttachmentId,
    mime: ImageMime,
    images: &BTreeMap<AttachmentId, Vec<u8>>,
) -> Option<Value> {
    images.get(attachment).map(|bytes| {
        json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": mime.as_str(),
                "data": STANDARD.encode(bytes),
            },
        })
    })
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
