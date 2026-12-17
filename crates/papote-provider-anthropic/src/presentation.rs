//! Presentation: the neutral request as a Messages API body.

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

/// Builds `POST /v1/messages` bodies, streaming.
#[derive(Debug, Clone, Copy, Default)]
pub struct AnthropicPresentation;

impl Presentation for AnthropicPresentation {
    fn present(&self, request: &ModelRequest) -> Result<Value, ProviderError> {
        let mut messages: Vec<(&'static str, Vec<Value>)> = Vec::new();
        for msg in &request.messages {
            let (role, content) = blocks(msg, &request.attachments);
            if content.is_empty() {
                continue;
            }
            // The API merges consecutive turns of one role; doing it here keeps tool results
            // and a following user text in one user turn, results first.
            match messages.last_mut() {
                Some((last, items)) if *last == role => items.extend(content),
                _ => messages.push((role, content)),
            }
        }
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.input_schema }))
            .collect();
        let mut body = json!({
            "model": request.model,
            "max_tokens": request.max_tokens,
            "stream": true,
            "system": request.system,
            "messages": messages
                .into_iter()
                .map(|(role, content)| json!({ "role": role, "content": content }))
                .collect::<Vec<_>>(),
        });
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools);
        }
        // Messages API: `output_config.effort` (low, medium, high, xhigh, max); absent, the
        // model's default. Papote's four levels map to the same names.
        if let Some(effort) = request.effort {
            body["output_config"] = json!({ "effort": effort.as_str() });
        }
        Ok(body)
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
mod tests {
    use super::*;
    use papote_core::choice::Effort;
    use papote_core::ids::{ConversationId, MessageId, RunId, ToolCallId};
    use papote_core::message::MessageStatus;
    use papote_core::provider::ToolSpec;
    use papote_core::time::Timestamp;

    fn msg(n: u8, role: Role, blocks: Vec<Block>) -> Message {
        Message {
            id: MessageId::parse(&format!("m_{n:026}")).unwrap(),
            conversation_id: ConversationId::parse(&format!("c_{:026}", 0)).unwrap(),
            turn_id: RunId::parse(&format!("r_{:026}", 0)).unwrap(),
            role,
            status: MessageStatus::Complete,
            created_at: Timestamp(0),
            blocks,
        }
    }

    #[test]
    fn maps_roles_tools_and_results() {
        let call = ToolCallId("toolu_1".into());
        let request = ModelRequest {
            model: "claude-sonnet-5-5".into(),
            system: "Be brief.".into(),
            messages: vec![
                msg(
                    1,
                    Role::User,
                    vec![Block::Text {
                        text: "Pick.".into(),
                    }],
                ),
                msg(
                    2,
                    Role::Assistant,
                    vec![
                        Block::Thinking {
                            text: "hmm".into(),
                            signature: Some("sig".into()),
                        },
                        Block::Thinking {
                            text: "unsigned".into(),
                            signature: None,
                        },
                        Block::ToolCall {
                            id: call.clone(),
                            name: "papote.ask".into(),
                            input: json!({ "q": 1 }),
                            started_at: None,
                        },
                    ],
                ),
                msg(
                    3,
                    Role::Tool,
                    vec![Block::ToolResult {
                        tool_call_id: call,
                        content: "Database: SQLite".into(),
                        is_error: false,
                        command: None,
                        failure: None,
                        images: Vec::new(),
                    }],
                ),
                msg(
                    4,
                    Role::User,
                    vec![Block::Text {
                        text: "Go on.".into(),
                    }],
                ),
            ],
            tools: vec![ToolSpec {
                name: "papote__ask".into(),
                description: "Ask.".into(),
                input_schema: json!({ "type": "object" }),
            }],
            max_tokens: 1024,
            effort: None,
            attachments: BTreeMap::new(),
        };
        let body = AnthropicPresentation.present(&request).unwrap();
        assert!(
            body.get("output_config").is_none(),
            "no effort: the model's default"
        );
        assert_eq!(body["stream"], true);
        assert_eq!(body["system"], "Be brief.");
        assert_eq!(body["tools"][0]["name"], "papote__ask");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(
            msgs.len(),
            3,
            "the tool result and the next text share a user turn"
        );
        assert_eq!(
            msgs[1]["content"].as_array().unwrap().len(),
            2,
            "unsigned reasoning dropped"
        );
        assert_eq!(msgs[1]["content"][1]["name"], "papote__ask");
        assert_eq!(msgs[2]["content"][0]["type"], "tool_result");
        assert_eq!(msgs[2]["content"][0]["tool_use_id"], "toolu_1");
        assert_eq!(msgs[2]["content"][1]["text"], "Go on.");

        let with_effort = ModelRequest {
            effort: Some(Effort::Max),
            ..request
        };
        let body = AnthropicPresentation.present(&with_effort).unwrap();
        assert_eq!(body["output_config"], json!({ "effort": "max" }));
    }

    fn image_request(with_bytes: bool) -> ModelRequest {
        let id = AttachmentId::parse(&format!("a_{:026}", 7)).unwrap();
        let attachments = with_bytes
            .then(|| (id.clone(), b"\x89PNG-bytes".to_vec()))
            .into_iter()
            .collect();
        ModelRequest {
            model: "claude-sonnet-5-5".into(),
            system: String::new(),
            messages: vec![msg(
                1,
                Role::User,
                vec![
                    Block::Image {
                        attachment: id,
                        mime: papote_core::attachment::ImageMime::Png,
                        width: 1280,
                        height: 720,
                        size: 10,
                    },
                    Block::Text {
                        text: "What is this?".into(),
                    },
                ],
            )],
            tools: Vec::new(),
            max_tokens: 1024,
            effort: None,
            attachments,
        }
    }

    #[test]
    fn a_file_goes_as_the_text_of_its_path_never_its_bytes() {
        let id = AttachmentId::parse(&format!("a_{:026}", 8)).unwrap();
        let path = format!(".papote/attachments/c_{:026}/report.pdf", 1);
        let request = ModelRequest {
            messages: vec![msg(
                1,
                Role::User,
                vec![
                    Block::File {
                        attachment: id,
                        name: "report.pdf".into(),
                        path: path.clone(),
                        size: 120 * 1024,
                    },
                    Block::Text {
                        text: "Summarise it.".into(),
                    },
                ],
            )],
            ..image_request(false)
        };
        let body = AnthropicPresentation.present(&request).unwrap();
        let content = &body["messages"][0]["content"];
        assert_eq!(
            content[0],
            json!({ "type": "text", "text": format!(
                "[file attached: report.pdf (120 KB), saved at {path} in the working folder]"
            ) })
        );
        assert_eq!(content[1]["text"], "Summarise it.");
    }

    #[test]
    fn an_image_goes_as_a_base64_block_before_its_text() {
        let body = AnthropicPresentation.present(&image_request(true)).unwrap();
        let content = &body["messages"][0]["content"];
        assert_eq!(
            content[0],
            json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": "image/png",
                    "data": STANDARD.encode(b"\x89PNG-bytes"),
                },
            })
        );
        assert_eq!(
            content[1],
            json!({ "type": "text", "text": "What is this?" })
        );
    }

    #[test]
    fn an_image_without_bytes_is_named_for_a_model_that_reads_none() {
        let body = AnthropicPresentation
            .present(&image_request(false))
            .unwrap();
        let content = &body["messages"][0]["content"];
        assert_eq!(
            content[0],
            json!({
                "type": "text",
                "text": "[image 1280×720 PNG: not sent, this model cannot read images]",
            })
        );
        assert!(!body.to_string().contains("\"image\""));
    }

    /// A result of the screenshot tool, with one image, after its call.
    fn shot_request(with_bytes: bool) -> ModelRequest {
        let id = AttachmentId::parse(&format!("a_{:026}", 8)).unwrap();
        let call = ToolCallId("toolu_9".into());
        let attachments = with_bytes
            .then(|| (id.clone(), b"PNG-shot".to_vec()))
            .into_iter()
            .collect();
        ModelRequest {
            model: "claude-sonnet-5-5".into(),
            system: String::new(),
            messages: vec![
                msg(
                    1,
                    Role::Assistant,
                    vec![Block::ToolCall {
                        id: call.clone(),
                        name: "browser.screenshot".into(),
                        input: json!({}),
                        started_at: None,
                    }],
                ),
                msg(
                    2,
                    Role::Tool,
                    vec![Block::ToolResult {
                        tool_call_id: call,
                        content: "The page.".into(),
                        is_error: false,
                        command: None,
                        failure: None,
                        images: vec![ToolImage {
                            attachment: id,
                            mime: ImageMime::Png,
                            width: 1280,
                            height: 720,
                            size: 10,
                            path: Some("C:/shots/page.png".into()),
                        }],
                    }],
                ),
            ],
            tools: Vec::new(),
            max_tokens: 1024,
            effort: None,
            attachments,
        }
    }

    #[test]
    fn a_tools_image_goes_as_an_image_block_inside_its_result() {
        let body = AnthropicPresentation.present(&shot_request(true)).unwrap();
        assert_eq!(
            body["messages"][1]["content"][0],
            json!({
                "type": "tool_result", "tool_use_id": "toolu_9", "is_error": false,
                "content": [
                    { "type": "text", "text": "The page." },
                    { "type": "image", "source": {
                        "type": "base64", "media_type": "image/png",
                        "data": STANDARD.encode(b"PNG-shot"),
                    } },
                ],
            })
        );
    }

    #[test]
    fn a_tools_image_without_bytes_is_named_without_its_unlabelled_saved_file() {
        // The path is a plugin's words, named only between its markers by the engine, which
        // knows the plugin; this fallback does not, so it leaves the path out.
        let body = AnthropicPresentation.present(&shot_request(false)).unwrap();
        assert_eq!(
            body["messages"][1]["content"][0]["content"][1],
            json!({
                "type": "text",
                "text": "[image 1280×720 PNG: not sent, this model cannot read images]",
            })
        );
    }
}
