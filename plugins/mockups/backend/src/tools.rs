//! The agent's tools (`mockups.list` outside): list, read, write, show, move and delete. A field the
//! agent sends that a tool does not know is left out, a `null` counts as absent, and a refusal is
//! the tool's result with `isError`, its text saying what to change, so the model can retry.
//! `write` and `show` leave a card in the conversation: the mockup's picture, drawn by the plugin's
//! `conversation.card` view.

use papote_plugin_sdk::ToolResult;
use serde_json::{Value, json};

use crate::check::check;
use crate::names::{Kind, link_of};
use crate::store::{Mockup, Store, StoreError};

/// The most a card may hold, as JSON (the core keeps at most 256 KiB).
const MAX_CARD: usize = 250 * 1024;

pub fn tools() -> Value {
    let id = json!({ "type": "string", "description": "The mockup's id, as list gives it: its folder and name, `/`-separated (\"auth/Sign in\")." });
    let name = json!({ "type": "string", "description": "A short name, a few words; it is the file's name, so no / \\ : * ? \" < > |." });
    let dir = json!({ "type": "string", "description": "The folder it is filed in, `/`-separated (\"settings/plugins\"); \"\" or absent for the top level." });
    let kind = json!({
        "type": "string",
        "enum": ["ui", "wireframe", "html"],
        "description": "ui: a tree of Papote's own ui-* components as JSON, for a screen of Papote or of a Papote plugin. \
                        wireframe: PlantUML Salt, for a quick sketch of any screen. html: a page in HTML and CSS, for any other product's screen. \
                        Read the guide of this plugin for each format.",
    });
    json!([
        {
            "name": "list",
            "description": "Lists this workspace's mockups: each one's id, name, folder, kind and file (relative to the workspace folder).",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "read",
            "description": "A mockup's text, with its kind, its file, the fence language that draws it in Markdown and its link \
                            (`link`, percent-encoded: write it as it is as a Markdown link's target).",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"] },
        },
        {
            "name": "write",
            "description": "Writes a mockup, a proposed screen, in .papote/mockups: a new one, or with replace one of the same name in the same folder. \
                            The person sees its picture in the conversation, and in the Mockups tab. Answers its id, its file, the fence language \
                            that shows it in a Wiki page, its mockup: link, and notes on what the picture leaves out.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": name, "dir": dir, "kind": kind,
                    "source": { "type": "string", "description": "The mockup's whole text, in the format of its kind, at most 200,000 bytes." },
                    "replace": { "type": "boolean", "description": "true to write over a mockup of the same name in that folder; else it is refused." },
                },
                "required": ["name", "kind", "source"],
            },
        },
        {
            "name": "show",
            "description": "Shows a mockup's picture to the person in the conversation, without changing it.",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"] },
        },
        {
            "name": "move",
            "description": "Renames a mockup or files it in another folder; what is not given stays.",
            "inputSchema": { "type": "object", "properties": { "id": id, "name": name, "dir": dir }, "required": ["id"] },
        },
        {
            "name": "delete",
            "description": "Deletes a mockup's file.",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"] },
        },
    ])
}

pub fn writes(name: &str) -> bool {
    matches!(name, "write" | "move" | "delete")
}

/// A mockup as the tools and the views name it.
pub fn summary(m: &Mockup) -> Value {
    json!({ "id": m.id(), "name": m.name, "dir": m.dir, "kind": m.kind.as_str(), "path": m.path(), "bytes": m.bytes })
}

fn text<'a>(arguments: &'a Value, field: &str) -> Option<&'a str> {
    arguments.get(field).and_then(Value::as_str)
}

fn required<'a>(arguments: &'a Value, field: &str, what: &str) -> Result<&'a str, String> {
    text(arguments, field).filter(|v| !v.trim().is_empty()).ok_or_else(|| format!("{field} is required: {what}"))
}

/// The card showing `mockup`, unless it is too large for one.
fn with_card(result: ToolResult, mockup: &Mockup, source: &str) -> ToolResult {
    let data = json!({ "id": mockup.id(), "name": mockup.name, "kind": mockup.kind.as_str(), "path": mockup.path(), "source": source });
    if data.to_string().len() > MAX_CARD {
        return result;
    }
    let fallback = format!("Mockup {} ({}), {}", mockup.name, mockup.kind, mockup.path());
    result.with_card("mockup", data, fallback)
}

/// Runs tool `name`; the error is the text the model reads.
pub fn call(store: &Store, name: &str, arguments: &Value) -> Result<ToolResult, String> {
    let refused = |e: StoreError| e.to_string();
    match name {
        "list" => {
            let all = store.list().map_err(refused)?;
            Ok(ToolResult::json(&json!({ "folder": crate::store::FOLDER, "mockups": all.iter().map(summary).collect::<Vec<_>>() })))
        }
        "read" => {
            let mockup = store.find(required(arguments, "id", "the mockup's id, as list gives it")?).map_err(refused)?;
            let source = store.read(&mockup).map_err(refused)?;
            let mut value = summary(&mockup);
            value["fence"] = json!(mockup.kind.fence());
            value["link"] = json!(link_of(&mockup.id()));
            value["source"] = json!(source);
            Ok(ToolResult::json(&value))
        }
        "write" => {
            let kind_text = required(arguments, "kind", "ui, wireframe or html")?;
            let kind = Kind::parse(kind_text).ok_or_else(|| format!("kind is ui, wireframe or html, not {kind_text:?}"))?;
            let source = text(arguments, "source").ok_or("source is required: the mockup's whole text")?;
            let notes = check(kind, source).map_err(|why| format!("the mockup was not written: {why}"))?;
            let name = required(arguments, "name", "a short name for the mockup")?;
            let dir = text(arguments, "dir").unwrap_or_default();
            let replace = arguments.get("replace").and_then(Value::as_bool).unwrap_or(false);
            let written = store.write(name, dir, kind, source, replace).map_err(refused)?;
            let mut value = summary(&written.mockup);
            value["created"] = json!(written.created);
            value["fence"] = json!(kind.fence());
            value["link"] = json!(link_of(&written.mockup.id()));
            if !notes.is_empty() {
                value["notes"] = json!(notes);
            }
            Ok(with_card(ToolResult::json(&value), &written.mockup, source))
        }
        "show" => {
            let mockup = store.find(required(arguments, "id", "the mockup's id, as list gives it")?).map_err(refused)?;
            let source = store.read(&mockup).map_err(refused)?;
            let text = format!("Shown to the person: {} ({}).", mockup.id(), mockup.kind);
            Ok(with_card(ToolResult::text(text), &mockup, &source))
        }
        "move" => {
            let id = required(arguments, "id", "the mockup's id, as list gives it")?;
            let moved = store.rename(id, text(arguments, "name"), text(arguments, "dir")).map_err(refused)?;
            Ok(ToolResult::json(&summary(&moved)))
        }
        "delete" => {
            let deleted = store.delete(required(arguments, "id", "the mockup's id, as list gives it")?).map_err(refused)?;
            Ok(ToolResult::json(&json!({ "deleted": deleted.id(), "path": deleted.path() })))
        }
        other => Err(format!("there is no tool named {other:?}")),
    }
}
