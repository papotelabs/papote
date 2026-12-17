//! Agent tools in MCP (wiki: Agent protocol › Tools in MCP): what `tools/call` gives a tool and
//! what the tool answers, with the card Papote draws in the conversation.

use serde_json::{Value, json};

/// The MCP revision Papote speaks, and the only one this crate answers `initialize` with,
/// whatever the client asked: a client that cannot speak it ends the session.
pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
/// The key of a card in a tool result's `_meta`.
pub const CARD_META: &str = "papote/card";

/// The key, in a `tools/call`'s `_meta`, of the folder the call works in, absolute: the calling
/// conversation's own folder (a worktree) when it has one, else the workspace folder. Left out
/// when there is neither. Set by the host only.
pub const WORKING_FOLDER_META: &str = "papote/workingFolder";

/// The key, in a `tools/call`'s `_meta`, of the folder of the workspace the call runs in,
/// absolute, displayed as [`WORKING_FOLDER_META`] is, so the two compare as strings: whether the
/// working folder is inside the workspace, and where relative to it. Left out when the workspace
/// has no folder. Set by the host only.
pub const WORKSPACE_FOLDER_META: &str = "papote/workspaceFolder";

/// One `tools/call`, read: the tool's bare name, its arguments and the call's `_meta`.
#[derive(Debug, Clone, Copy)]
pub struct ToolCall<'a> {
    /// The bare name, as `tools/list` gave it (the model sees `<plugin>__<name>`).
    pub name: &'a str,
    /// The arguments: an object, or `Null` when the call gave none or not an object (read both with
    /// [`Args`](crate::Args), which takes `Null` as no argument). The
    /// core does not check them against the input schema; the tool does.
    pub arguments: &'a Value,
    /// The call's `_meta` ([`WORKING_FOLDER_META`], [`WORKSPACE_FOLDER_META`],
    /// `papote/workspace`, `papote/conversation`), `Null` when it had none.
    pub meta: &'a Value,
}

impl<'a> ToolCall<'a> {
    /// Reads `tools/call`'s params.
    pub fn parse(params: &'a Value) -> ToolCall<'a> {
        let arguments = match &params["arguments"] {
            v @ Value::Object(_) => v,
            _ => &Value::Null,
        };
        ToolCall {
            name: params["name"].as_str().unwrap_or_default(),
            arguments,
            meta: &params["_meta"],
        }
    }
}

/// A card a tool result shows in the conversation: drawn by the plugin's `conversation.card`
/// view for `kind`, else as `fallback`. `data` is saved with the conversation and never changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// Which card the plugin's view draws (`dice`).
    pub kind: String,
    /// What it draws from, at most 256 KiB as JSON.
    pub data: Value,
    /// Plain text, not empty, for where the card cannot be drawn.
    pub fallback: String,
}

/// An image a tool result carries, as MCP's `image` content item: the core decodes `data`,
/// checks it (type, size) and shows it to a model that reads images.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolImage {
    /// The image's bytes in base64, as given: nothing here decodes or re-encodes it.
    pub data: String,
    /// Its MIME type (`image/png`, `image/jpeg`, …).
    pub mime_type: String,
    /// Where the tool saved the image, if it did (at most 1024 characters): kept with the image
    /// as `_meta["papote/path"]` so a model that reads no images is told where the file is.
    pub path: Option<String>,
}

/// The key of an image item's `_meta` that holds the file's path.
pub const IMAGE_PATH_META: &str = "papote/path";

/// What a tool answers: text for the model, maybe images and a card for the person. A tool's
/// own failure (bad arguments, a refusal) is a result with `is_error`, which the model reads
/// and may act on, never a JSON-RPC error.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    /// For the model.
    pub text: String,
    /// The tool failed; `text` says why.
    pub is_error: bool,
    /// Shown in the conversation.
    pub card: Option<Card>,
    /// Images the model sees, after the text, in order.
    pub images: Vec<ToolImage>,
}

impl ToolResult {
    /// A result of `text`.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: false,
            card: None,
            images: Vec::new(),
        }
    }

    /// A result whose text is `value` as JSON, for a tool that answers data.
    pub fn json(value: &Value) -> Self {
        Self::text(value.to_string())
    }

    /// A failed tool's result: the model reads `message`.
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            text: message.into(),
            is_error: true,
            card: None,
            images: Vec::new(),
        }
    }

    /// The same result with an image after the text. `data` is base64, passed on untouched;
    /// `path` is where the file was saved, if it was.
    pub fn with_image(
        mut self,
        mime_type: impl Into<String>,
        data: impl Into<String>,
        path: Option<String>,
    ) -> Self {
        self.images.push(ToolImage {
            data: data.into(),
            mime_type: mime_type.into(),
            path,
        });
        self
    }

    /// The same result showing `card`.
    pub fn with_card(
        mut self,
        kind: impl Into<String>,
        data: Value,
        fallback: impl Into<String>,
    ) -> Self {
        self.card = Some(Card {
            kind: kind.into(),
            data,
            fallback: fallback.into(),
        });
        self
    }

    /// MCP's `CallToolResult`: the text item, then one `image` item per image.
    pub fn to_json(&self) -> Value {
        let mut content = vec![json!({ "type": "text", "text": self.text })];
        for image in &self.images {
            let mut item =
                json!({ "type": "image", "data": image.data, "mimeType": image.mime_type });
            if let Some(path) = &image.path {
                item["_meta"] = json!({ IMAGE_PATH_META: path });
            }
            content.push(item);
        }
        let mut out = json!({ "content": content });
        if self.is_error {
            out["isError"] = json!(true);
        }
        if let Some(c) = &self.card {
            out["_meta"] =
                json!({ CARD_META: { "kind": c.kind, "data": c.data, "fallback": c.fallback } });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_call_whose_arguments_are_an_object_or_null() {
        let params = json!({ "name": "roll", "arguments": { "n": 2 },
            "_meta": { "papote/workingFolder": "/w/.papote/work/a", "papote/workspaceFolder": "/w" } });
        let call = ToolCall::parse(&params);
        assert_eq!(
            (
                call.name,
                call.arguments,
                &call.meta[WORKING_FOLDER_META],
                &call.meta[WORKSPACE_FOLDER_META]
            ),
            (
                "roll",
                &json!({ "n": 2 }),
                &json!("/w/.papote/work/a"),
                &json!("/w")
            )
        );
        for params in [
            json!({ "name": "x" }),
            json!({ "name": "x", "arguments": [1] }),
            json!(null),
        ] {
            assert_eq!(ToolCall::parse(&params).arguments, &Value::Null);
        }
    }

    #[test]
    fn results_are_mcp_call_tool_results() {
        assert_eq!(
            ToolResult::text("ok").to_json(),
            json!({ "content": [{ "type": "text", "text": "ok" }] })
        );
        assert_eq!(ToolResult::json(&json!({ "a": 1 })).text, r#"{"a":1}"#);
        assert_eq!(ToolResult::error("no").to_json()["isError"], true);
        let card = ToolResult::text("Rolled 4.")
            .with_card("dice", json!({ "total": 4 }), "Dice: 4")
            .to_json();
        assert_eq!(
            card["_meta"]["papote/card"],
            json!({ "kind": "dice", "data": { "total": 4 }, "fallback": "Dice: 4" })
        );
        assert_eq!(card.get("isError"), None);
    }

    #[test]
    fn an_image_follows_the_text_with_its_path_in_meta() {
        let result = ToolResult::text("Shot.")
            .with_image("image/png", "AAAA", Some("/d/shot.png".into()))
            .with_image("image/jpeg", "BBBB", None)
            .to_json();
        assert_eq!(
            result,
            json!({ "content": [
                { "type": "text", "text": "Shot." },
                { "type": "image", "data": "AAAA", "mimeType": "image/png",
                  "_meta": { "papote/path": "/d/shot.png" } },
                { "type": "image", "data": "BBBB", "mimeType": "image/jpeg" },
            ] })
        );
    }
}
