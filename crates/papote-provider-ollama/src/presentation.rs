//! Presentation: the neutral request as an `/api/chat` body, streaming.
//!
//! The system prompt is the first message. A user's images ride in its `images` (base64); an
//! assistant turn carries its text and its `tool_calls` (arguments as a JSON object, with the
//! call's id); each tool result is a `role: tool` message naming the call (`tool_call_id`) and
//! its tool (`tool_name`). Results' images follow the results in a user message naming the
//! call. Reasoning is not sent back, as on the OpenAI-compatible path.
//!
//! `truncate: false` makes Ollama refuse a prompt longer than the context instead of cutting
//! its start; `options.num_predict` is the output cap. The network adds `options.num_ctx`
//! ([`crate::window`]), which needs the model's maximum.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::not_sent;
use papote_core::ids::AttachmentId;
use papote_core::message::{Block, Message, Role, ToolImage};
use papote_core::provider::{ModelRequest, Presentation, ProviderError};
use papote_core::tools::wire_name;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

/// Builds `POST /api/chat` bodies. The effort is not sent: Ollama's models take none.
#[derive(Debug, Clone, Copy, Default)]
pub struct OllamaPresentation;

/// A message before it is written out; consecutive user ones are merged.
enum Wire {
    User {
        texts: Vec<String>,
        images: Vec<String>,
    },
    Assistant {
        text: String,
        calls: Vec<Value>,
    },
    Tool {
        id: String,
        name: Option<String>,
        content: String,
    },
}

impl Presentation for OllamaPresentation {
    fn present(&self, request: &ModelRequest) -> Result<Value, ProviderError> {
        let mut wire: Vec<Wire> = Vec::new();
        // The wire name of each call, for its result's `tool_name`.
        let mut names: HashMap<String, String> = HashMap::new();
        for msg in &request.messages {
            add(&mut wire, &mut names, msg, &request.attachments);
        }
        let mut messages = Vec::with_capacity(wire.len() + 1);
        if !request.system.is_empty() {
            messages.push(json!({ "role": "system", "content": request.system }));
        }
        messages.extend(wire.into_iter().map(render));
        let mut body = Map::new();
        body.insert("model".into(), json!(request.model));
        body.insert("stream".into(), json!(true));
        body.insert("truncate".into(), json!(false));
        body.insert("messages".into(), Value::Array(messages));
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
        body.insert(
            "options".into(),
            json!({ "num_predict": request.max_tokens }),
        );
        Ok(Value::Object(body))
    }
}

/// Adds `texts` and `images` as a user message, merged into the last one when it is a user's.
fn push_user(wire: &mut Vec<Wire>, texts: Vec<String>, images: Vec<String>) {
    if texts.is_empty() && images.is_empty() {
        return;
    }
    match wire.last_mut() {
        Some(Wire::User {
            texts: last_texts,
            images: last_images,
        }) => {
            last_texts.extend(texts);
            last_images.extend(images);
        }
        _ => wire.push(Wire::User { texts, images }),
    }
}

/// The messages of `msg`, in its blocks' order, noting each call's name in `names`.
fn add(
    wire: &mut Vec<Wire>,
    names: &mut HashMap<String, String>,
    msg: &Message,
    bytes: &BTreeMap<AttachmentId, Vec<u8>>,
) {
    match msg.role {
        Role::Assistant => {
            let mut texts = Vec::new();
            let mut calls = Vec::new();
            for block in &msg.blocks {
                match block {
                    Block::Text { text } if !text.is_empty() => texts.push(text.as_str()),
                    Block::ToolCall {
                        id, name, input, ..
                    } => {
                        let name = wire_name(name);
                        names.insert(id.0.clone(), name.clone());
                        calls.push(json!({
                            "id": id.0, "function": { "name": name, "arguments": arguments(input) },
                        }));
                    }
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
            let mut texts = Vec::new();
            let mut images = Vec::new();
            for block in &msg.blocks {
                match block {
                    Block::Text { text } if !text.is_empty() => texts.push(text.clone()),
                    Block::Image {
                        attachment,
                        mime,
                        width,
                        height,
                        ..
                    } => match bytes.get(attachment) {
                        Some(b) => images.push(STANDARD.encode(b)),
                        // No bytes: the engine loads none for a model that reads no image.
                        None => texts.push(not_sent(*mime, *width, *height)),
                    },
                    Block::ToolResult {
                        tool_call_id,
                        content,
                        is_error,
                        images: shots,
                        ..
                    } => {
                        let (content, sent) = result(content, *is_error, shots, bytes);
                        let id = tool_call_id.0.clone();
                        if !sent.is_empty() {
                            texts.push(format!("The images of the result of tool call {id}:"));
                            images.extend(sent);
                        }
                        let name = names.get(&id).cloned();
                        wire.push(Wire::Tool { id, name, content });
                    }
                    _ => {}
                }
            }
            push_user(wire, texts, images);
        }
    }
}

/// A call's arguments as Ollama takes them: an object (a model's non-object input is wrapped,
/// as Ollama refuses anything else there).
fn arguments(input: &Value) -> Value {
    match input {
        Value::Object(_) => input.clone(),
        Value::Null => json!({}),
        other => json!({ "input": other }),
    }
}

/// A tool result's text (`Error: ` first on a failure, which the format cannot flag) and the
/// base64 of its images that have bytes; one without bytes is named in the text.
fn result(
    content: &str,
    is_error: bool,
    shots: &[ToolImage],
    bytes: &BTreeMap<AttachmentId, Vec<u8>>,
) -> (String, Vec<String>) {
    let mut text = if is_error {
        format!("Error: {content}")
    } else {
        content.to_owned()
    };
    let mut sent = Vec::new();
    for shot in shots {
        match bytes.get(&shot.attachment) {
            Some(b) => sent.push(STANDARD.encode(b)),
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

/// A message as the API takes it; an assistant's text is empty when it only calls tools.
fn render(w: Wire) -> Value {
    match w {
        Wire::User { texts, images } => {
            let mut m = json!({ "role": "user", "content": texts.join("\n\n") });
            if !images.is_empty() {
                m["images"] = json!(images);
            }
            m
        }
        Wire::Assistant { text, calls } => {
            let mut m = json!({ "role": "assistant", "content": text });
            if !calls.is_empty() {
                m["tool_calls"] = Value::Array(calls);
            }
            m
        }
        Wire::Tool { id, name, content } => {
            let mut m = json!({ "role": "tool", "tool_call_id": id, "content": content });
            if let Some(name) = name {
                m["tool_name"] = Value::String(name);
            }
            m
        }
    }
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
