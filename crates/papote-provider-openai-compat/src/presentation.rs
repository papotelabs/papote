//! Presentation: the neutral request as a chat-completions body.
//!
//! The system prompt is the first message (`role: system`). An assistant turn carries its text
//! and its `tool_calls` (arguments as a JSON string); each tool result is a `role: tool`
//! message. Results' images cannot ride in a tool message, so they follow the results in a
//! user message naming the call. Reasoning is not sent back: the format has no place for it.

use crate::config::CompatConfig;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::{ImageMime, not_sent};
use papote_core::choice::Effort;
use papote_core::ids::AttachmentId;
use papote_core::message::{Block, Message, Role, ToolImage};
use papote_core::provider::{ModelRequest, Presentation, ProviderError};
use papote_core::tools::wire_name;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Builds `POST /chat/completions` bodies, streaming. The effort is sent, as
/// `reasoning_effort`, only for a service whose config gives its words
/// ([`CompatConfig::reasoning_efforts`]): most refuse the field.
#[derive(Debug, Clone)]
pub struct CompatPresentation {
    include_usage: bool,
    short_tool_ids: bool,
    max_tokens_field: String,
    reasoning_efforts: Option<[&'static str; 4]>,
}

impl CompatPresentation {
    /// The presentation `config` asks for: whether to ask for usage, the output cap's field, and
    /// the effort's words.
    pub fn new(config: &CompatConfig) -> Self {
        Self {
            include_usage: config.include_usage,
            short_tool_ids: config.short_tool_ids,
            max_tokens_field: config.max_tokens_field.clone(),
            reasoning_efforts: config.reasoning_efforts,
        }
    }

    /// The service's word for `effort`; `None` when it takes none.
    fn effort_word(&self, effort: Effort) -> Option<&'static str> {
        let [low, medium, high, max] = self.reasoning_efforts?;
        Some(match effort {
            Effort::Low => low,
            Effort::Medium => medium,
            Effort::High => high,
            Effort::Max => max,
        })
    }
}

impl Default for CompatPresentation {
    /// Usage asked for, `max_tokens`, no effort.
    fn default() -> Self {
        Self::new(&CompatConfig::new(String::new(), None))
    }
}

/// A message before it is written out; consecutive user ones are merged.
enum Wire {
    User(Vec<Value>),
    Assistant { text: String, calls: Vec<Value> },
    Tool { id: String, content: String },
}

impl Presentation for CompatPresentation {
    fn present(&self, request: &ModelRequest) -> Result<Value, ProviderError> {
        let mut wire: Vec<Wire> = Vec::new();
        for msg in &request.messages {
            add(&mut wire, msg, &request.attachments, self.short_tool_ids);
        }
        let mut messages = Vec::with_capacity(wire.len() + 1);
        if !request.system.is_empty() {
            messages.push(json!({ "role": "system", "content": request.system }));
        }
        messages.extend(wire.into_iter().map(render));
        let mut body = Map::new();
        body.insert("model".into(), json!(request.model));
        body.insert("stream".into(), json!(true));
        body.insert("messages".into(), Value::Array(messages));
        body.insert(self.max_tokens_field.clone(), json!(request.max_tokens));
        if !request.tools.is_empty() {
            let tools = request
                .tools
                .iter()
                .map(|t| {
                    json!({ "type": "function", "function": {
                        "name": t.name, "description": t.description, "parameters": t.input_schema,
                    } })
                })
                .collect();
            body.insert("tools".into(), Value::Array(tools));
        }
        if self.include_usage {
            body.insert("stream_options".into(), json!({ "include_usage": true }));
        }
        if let Some(word) = request.effort.and_then(|e| self.effort_word(e)) {
            body.insert("reasoning_effort".into(), json!(word));
        }
        Ok(Value::Object(body))
    }
}

/// Adds `parts` as a user message, merged into the last one when it is a user's too.
fn push_user(wire: &mut Vec<Wire>, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    match wire.last_mut() {
        Some(Wire::User(last)) => last.extend(parts),
        _ => wire.push(Wire::User(parts)),
    }
}

fn text_part(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

/// A tool-call id as sent: as it is, or with `short` as nine ASCII letters and digits. An id
/// that already is nine of them is kept (Mistral's own, as the model made it); any other is
/// hashed (FNV-1a, which no run or machine changes) to nine base-62 characters, so a call and
/// its result, which carry the same id, still carry the same one.
fn wire_id(id: &str, short: bool) -> String {
    const DIGITS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    if !short || (id.len() == 9 && id.bytes().all(|b| b.is_ascii_alphanumeric())) {
        return id.to_owned();
    }
    let mut hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    (0..9)
        .map(|_| {
            let digit = DIGITS[(hash % 62) as usize];
            hash /= 62;
            char::from(digit)
        })
        .collect()
}

/// The messages of `msg`, in its blocks' order (a sent message holds its images first).
/// `short` writes the tool-call ids as [`wire_id`] does.
fn add(wire: &mut Vec<Wire>, msg: &Message, images: &BTreeMap<AttachmentId, Vec<u8>>, short: bool) {
    match msg.role {
        Role::Assistant => {
            let mut texts = Vec::new();
            let mut calls = Vec::new();
            for block in &msg.blocks {
                match block {
                    Block::Text { text } if !text.is_empty() => texts.push(text.as_str()),
                    Block::ToolCall {
                        id, name, input, ..
                    } => calls.push(json!({
                        "id": wire_id(&id.0, short), "type": "function",
                        "function": { "name": wire_name(name), "arguments": input.to_string() },
                    })),
                    _ => {}
                }
            }
            if !texts.is_empty() || !calls.is_empty() {
                let text = texts.join("\n\n");
                wire.push(Wire::Assistant { text, calls });
            }
        }
        Role::User | Role::Tool => {
            // A user's text and images; for a tool message, what follows its results.
            let mut parts = Vec::new();
            for block in &msg.blocks {
                match block {
                    Block::Text { text } if !text.is_empty() => parts.push(text_part(text)),
                    Block::Image {
                        attachment,
                        mime,
                        width,
                        height,
                        ..
                    } => parts.push(image(attachment, *mime, images).unwrap_or_else(
                        // No bytes: the engine loads none for a model that reads no image.
                        || text_part(&not_sent(*mime, *width, *height)),
                    )),
                    Block::ToolResult {
                        tool_call_id,
                        content,
                        is_error,
                        images: shots,
                        ..
                    } => {
                        let (content, sent) = result(content, *is_error, shots, images);
                        let id = wire_id(&tool_call_id.0, short);
                        if !sent.is_empty() {
                            let lead = format!("The images of the result of tool call {id}:");
                            parts.push(text_part(&lead));
                            parts.extend(sent);
                        }
                        wire.push(Wire::Tool { id, content });
                    }
                    _ => {}
                }
            }
            push_user(wire, parts);
        }
    }
}

/// A tool result's text (`Error: ` first on a failure, which the format cannot flag) and the
/// image parts of its images that have bytes; one without bytes is named in the text.
fn result(
    content: &str,
    is_error: bool,
    shots: &[ToolImage],
    images: &BTreeMap<AttachmentId, Vec<u8>>,
) -> (String, Vec<Value>) {
    let mut text = if is_error {
        format!("Error: {content}")
    } else {
        content.to_owned()
    };
    let mut sent = Vec::new();
    for shot in shots {
        match image(&shot.attachment, shot.mime, images) {
            Some(part) => sent.push(part),
            None => {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&shot.not_sent(None));
            }
        }
    }
    (text, sent)
}

/// The `image_url` part of `attachment`, as a base64 data URL; `None` when the request holds
/// no bytes for it.
fn image(
    attachment: &AttachmentId,
    mime: ImageMime,
    images: &BTreeMap<AttachmentId, Vec<u8>>,
) -> Option<Value> {
    images.get(attachment).map(|bytes| {
        let url = format!("data:{};base64,{}", mime.as_str(), STANDARD.encode(bytes));
        json!({ "type": "image_url", "image_url": { "url": url } })
    })
}

/// A message as the API takes it. A user's content is a string when it is all text, else a
/// list of parts; an assistant's text is left out when it only calls tools.
fn render(w: Wire) -> Value {
    match w {
        Wire::User(parts) => {
            let all_text = parts.iter().all(|p| p["type"] == "text");
            let content = if all_text {
                let texts: Vec<&str> = parts.iter().filter_map(|p| p["text"].as_str()).collect();
                Value::String(texts.join("\n\n"))
            } else {
                Value::Array(parts)
            };
            json!({ "role": "user", "content": content })
        }
        Wire::Assistant { text, calls } => {
            let mut m = json!({ "role": "assistant" });
            if !text.is_empty() {
                m["content"] = Value::String(text);
            }
            if !calls.is_empty() {
                m["tool_calls"] = Value::Array(calls);
            }
            m
        }
        Wire::Tool { id, content } => {
            json!({ "role": "tool", "tool_call_id": id, "content": content })
        }
    }
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
