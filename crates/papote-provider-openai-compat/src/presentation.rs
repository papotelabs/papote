//! Presentation: the neutral request as a Chat Completions body.
//!
//! Papote's history maps to the API's roles: the system prompt first, a user message per run of
//! user text and images, an assistant message with its text and `tool_calls`, then one `tool`
//! message per result. A `tool` message holds text only, so the images a tool returned follow
//! the results in a user message, once every result of that call has been given (the API wants
//! the results right after the call). Reasoning blocks are not sent back: this API has no
//! signed reasoning to return.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::{ImageMime, not_sent};
use papote_core::choice::Effort;
use papote_core::ids::AttachmentId;
use papote_core::message::{Block, Message, Role};
use papote_core::provider::{ModelRequest, Presentation, ProviderError};
use papote_core::tools::wire_name;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// What differs between OpenAI-compatible servers in the request body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialect {
    /// The output cap's field: OpenAI's reasoning models take only `max_completion_tokens`;
    /// most other servers know `max_tokens` alone.
    pub max_tokens_field: &'static str,
    /// Sends `stream_options: {include_usage: true}`, so the last chunk carries the usage.
    pub stream_usage: bool,
    /// The `reasoning_effort` word for each of Papote's efforts (low, medium, high, max);
    /// `None`: never sent. Only sent for a model whose option takes an effort.
    pub efforts: Option<[&'static str; 4]>,
}

impl Dialect {
    /// OpenAI's own API.
    pub const OPENAI: Dialect = Dialect {
        max_tokens_field: "max_completion_tokens",
        stream_usage: true,
        // `xhigh` exists on some models only: `max` asks for `high`, which every reasoning
        // model takes (platform.openai.com, as known 2026-12).
        efforts: Some(["low", "medium", "high", "high"]),
    };

    /// The common subset other servers (Ollama, Mistral…) take.
    pub const PLAIN: Dialect = Dialect {
        max_tokens_field: "max_tokens",
        stream_usage: true,
        efforts: None,
    };

    fn effort(&self, effort: Effort) -> Option<&'static str> {
        let words = self.efforts?;
        Some(match effort {
            Effort::Low => words[0],
            Effort::Medium => words[1],
            Effort::High => words[2],
            Effort::Max => words[3],
        })
    }
}

/// Builds `POST <base>/chat/completions` bodies, streaming.
#[derive(Debug, Clone)]
pub struct CompatPresentation {
    /// The server's dialect.
    pub dialect: Dialect,
}

impl Presentation for CompatPresentation {
    fn present(&self, request: &ModelRequest) -> Result<Value, ProviderError> {
        let mut out = Messages::default();
        if !request.system.is_empty() {
            out.messages
                .push(json!({ "role": "system", "content": request.system }));
        }
        for msg in &request.messages {
            match msg.role {
                Role::Assistant => out.assistant(msg),
                Role::User | Role::Tool => out.user_or_tool(msg, &request.attachments),
            }
        }
        out.flush();
        let mut body = json!({
            "model": request.model,
            "messages": out.messages,
            "stream": true,
        });
        body[self.dialect.max_tokens_field] = json!(request.max_tokens);
        if self.dialect.stream_usage {
            body["stream_options"] = json!({ "include_usage": true });
        }
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.input_schema,
                        },
                    })
                })
                .collect();
        }
        if let Some(word) = request.effort.and_then(|e| self.dialect.effort(e)) {
            body["reasoning_effort"] = json!(word);
        }
        Ok(body)
    }
}

/// The messages built so far, and the user parts held back until the tool results end.
#[derive(Default)]
struct Messages {
    messages: Vec<Value>,
    pending: Vec<Value>,
}

impl Messages {
    /// The parts held back, as one user message.
    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let parts = std::mem::take(&mut self.pending);
        let content = match parts.as_slice() {
            [only] if only["type"] == "text" => only["text"].clone(),
            _ => Value::Array(parts),
        };
        self.messages
            .push(json!({ "role": "user", "content": content }));
    }

    /// An assistant message: its text, and its tool calls with their arguments as JSON text.
    /// Nothing when it has neither.
    fn assistant(&mut self, msg: &Message) {
        self.flush();
        let mut text = String::new();
        let mut calls = Vec::new();
        for block in &msg.blocks {
            match block {
                Block::Text { text: t } => text.push_str(t),
                Block::ToolCall {
                    id, name, input, ..
                } => calls.push(json!({
                    "id": id.0,
                    "type": "function",
                    "function": { "name": wire_name(name), "arguments": input.to_string() },
                })),
                _ => {}
            }
        }
        if text.is_empty() && calls.is_empty() {
            return;
        }
        let mut message = Map::new();
        message.insert("role".into(), json!("assistant"));
        message.insert(
            "content".into(),
            if text.is_empty() {
                Value::Null
            } else {
                Value::String(text)
            },
        );
        if !calls.is_empty() {
            message.insert("tool_calls".into(), Value::Array(calls));
        }
        self.messages.push(Value::Object(message));
    }

    /// Tool results as `tool` messages at once; text and images held back for the user
    /// message that follows them.
    fn user_or_tool(&mut self, msg: &Message, images: &BTreeMap<AttachmentId, Vec<u8>>) {
        for block in &msg.blocks {
            match block {
                Block::Text { text } if !text.is_empty() => {
                    self.pending.push(json!({ "type": "text", "text": text }));
                }
                Block::Image {
                    attachment,
                    mime,
                    width,
                    height,
                    ..
                } => self
                    .pending
                    .push(image(attachment, *mime, images).unwrap_or_else(
                        // No bytes: the engine loads none for a model that reads no image.
                        || json!({ "type": "text", "text": not_sent(*mime, *width, *height) }),
                    )),
                Block::ToolResult {
                    tool_call_id,
                    content,
                    is_error,
                    images: shots,
                    ..
                } => {
                    let mut text = if *is_error {
                        format!("Error: {content}")
                    } else {
                        content.clone()
                    };
                    if text.is_empty() {
                        text = "(no output)".to_owned();
                    }
                    self.messages.push(json!({
                        "role": "tool",
                        "tool_call_id": tool_call_id.0,
                        "content": text,
                    }));
                    if !shots.is_empty() {
                        self.pending.push(json!({
                            "type": "text",
                            "text": format!("The images tool call {} returned:", tool_call_id.0),
                        }));
                        for shot in shots {
                            self.pending.push(
                                image(&shot.attachment, shot.mime, images).unwrap_or_else(
                                    || json!({ "type": "text", "text": shot.not_sent(None) }),
                                ),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// The `image_url` part of `attachment`, as a data URL; `None` when the request holds no bytes
/// for it.
fn image(
    attachment: &AttachmentId,
    mime: ImageMime,
    images: &BTreeMap<AttachmentId, Vec<u8>>,
) -> Option<Value> {
    images.get(attachment).map(|bytes| {
        json!({
            "type": "image_url",
            "image_url": { "url": format!("data:{};base64,{}", mime.as_str(), STANDARD.encode(bytes)) },
        })
    })
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
