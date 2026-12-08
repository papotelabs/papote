//! The MCP side of the plugin protocol, without IO: what the core sends for `initialize`, and
//! how it reads `tools/list` and `tools/call` results (wiki: Agent protocol, Tools in MCP).

use super::names::{PluginId, check_card_kind, check_tool_name, tool_wire_name};
use crate::card::PluginCard;
use crate::provider::ToolSpec;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

/// The MCP revision the core speaks.
pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
/// Key of a card in a result's `_meta`.
pub const CARD_META: &str = "papote/card";
/// Key, in an `image` content item's `_meta`, of the path the tool saved the image at.
pub const IMAGE_PATH_META: &str = "papote/path";
/// Longest saved path of an image kept, in characters; a longer one is dropped. A path's size
/// (Windows' classic `MAX_PATH`), not a paragraph's: the path is the plugin's words shown to
/// the model, so it gets no more room than a path needs.
pub const MAX_IMAGE_PATH: usize = 260;
/// Largest `data` of a plugin card, serialized (*proposed*; it is saved with the conversation).
pub const MAX_CARD_DATA: usize = 256 * 1024;
/// Longest `fallback`, in characters; longer ones are cut.
pub const MAX_FALLBACK: usize = 1000;
/// Largest message line, in bytes without its newline, that a plugin process may write on
/// stdout: the host stops a plugin that writes a longer one. The runner refuses a component's
/// answer (`-32005`, reason `protocol`) or drops its notification past it, so a wasm plugin
/// is never stopped for its size; both read this one constant.
pub const MAX_LINE: usize = 4 * 1024 * 1024;
/// Longest tool `description` offered the model, in characters; a longer one is cut, with a
/// fault. It goes with every request, so one plugin cannot crowd the model's context with it.
pub const MAX_TOOL_DESCRIPTION: usize = 2_000;
/// Largest tool `inputSchema`, serialized, in bytes; a tool with a larger one is left out,
/// with a fault (a schema cut short would not describe the tool).
pub const MAX_TOOL_SCHEMA: usize = 32 * 1024;

/// `initialize` params: the core is the MCP client. `settings` are the plugin's resolved
/// settings in its workspace, sent as `_meta["papote/settings"]` (wiki: Plugin manifest, Stored
/// values), so it has them before its first call.
pub fn initialize_params(
    papote_version: &str,
    settings: &std::collections::BTreeMap<String, Value>,
) -> Value {
    json!({
        "protocolVersion": MCP_PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": { "name": "papote", "version": papote_version },
        "_meta": { super::settings::SETTINGS_META: settings },
    })
}

/// What a plugin tool call gave: text for the model, maybe images, and maybe a card.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutcome {
    /// The `content` texts, joined.
    pub content: String,
    /// `isError`.
    pub is_error: bool,
    /// The card from `_meta["papote/card"]`, when it was well formed.
    pub card: Option<ToolCard>,
    /// A failed call during which a secret read of the plugin was answered "locked": set by
    /// the host, never by the plugin (whose `_meta` cannot claim it). The tool result then
    /// carries [`crate::message::ToolFailure::SecretStoreLocked`].
    pub secret_store_locked: bool,
    /// The `image` items, in order, decoded but not yet checked: the engine holds them to its
    /// image limits and keeps them as attachments of the tool message.
    pub images: Vec<ReturnedImage>,
}

/// An image a tool returned, as read from its MCP `image` item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnedImage {
    /// Its bytes, decoded from `data`.
    pub bytes: Vec<u8>,
    /// Where the tool also saved it, from the item's `_meta["papote/path"]`: given to a model
    /// that reads no image in its place. Dropped when blank, over [`MAX_IMAGE_PATH`], or
    /// holding a control character or a bracket (it would write outside its line).
    pub path: Option<String>,
}

/// A card a tool result carried.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCard {
    /// `kind` and `data`.
    pub card: PluginCard,
    /// Plain text where it cannot be drawn.
    pub fallback: String,
}

/// Reads a `tools/call` result. A malformed card is dropped (the result is kept) and its fault
/// returned beside, for the plugin's log. An `image` item becomes one of
/// [`ToolOutcome::images`]; one whose `data` is missing or not base64 is named in the text.
pub fn tool_outcome(result: &Value) -> (ToolOutcome, Option<String>) {
    let items = result
        .get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut texts = Vec::new();
    let mut images = Vec::new();
    for item in items {
        match item.get("type").and_then(Value::as_str) {
            Some("text") => texts.push(
                item.get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            ),
            Some("image") => match read_image(item) {
                Some(image) => images.push(image),
                None => texts
                    .push("[image content omitted: its data is missing or not base64]".to_owned()),
            },
            Some(other) => texts.push(format!("[{other} content omitted]")),
            None => texts.push("[content omitted]".to_owned()),
        }
    }
    let content = capped(texts.join("\n"));
    let is_error = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let (card, fault) = match result.get("_meta").and_then(|m| m.get(CARD_META)) {
        None => (None, None),
        Some(raw) => match read_card(raw) {
            Ok(card) => (Some(card), None),
            Err(e) => (None, Some(format!("card dropped: {e}"))),
        },
    };
    (
        ToolOutcome {
            content,
            is_error,
            card,
            secret_store_locked: false,
            images,
        },
        fault,
    )
}

/// An MCP `image` item's bytes and saved path; `None` when its `data` is missing or not base64. Its
/// `mimeType` is not trusted: the engine reads the type from the bytes.
fn read_image(item: &Value) -> Option<ReturnedImage> {
    let data = item.get("data").and_then(Value::as_str)?;
    let bytes = STANDARD.decode(data).ok()?;
    let path = item
        .get("_meta")
        .and_then(|m| m.get(IMAGE_PATH_META))
        .and_then(Value::as_str)
        .filter(|p| is_plain_path(p))
        .map(str::to_owned);
    Some(ReturnedImage { bytes, path })
}

/// Whether a plugin's saved path may be named to the model. It is the plugin's words, shown
/// between the plugin's output markers after the core's image line
/// ([`crate::attachment::not_sent_at`]), and on one line in an outside agent's transcript: one
/// that is blank, longer than a path ([`MAX_IMAGE_PATH`]), breaks a line (a control character)
/// or holds a bracket (forging a marker) is dropped.
fn is_plain_path(path: &str) -> bool {
    !path.trim().is_empty()
        && path.chars().count() <= MAX_IMAGE_PATH
        && !path.chars().any(|c| c.is_control() || c == '[' || c == ']')
}

/// Characters of a plugin tool's `content` the model is given: the core's command tool's
/// default cap ([`crate::command::CommandLimits::result_chars`]). A plugin has no saved output
/// to page through, so past it the head and the tail are kept, with a line between saying how
/// much was left out; a plugin that returns more should page its own results.
pub const MAX_TOOL_CONTENT_CHARS: usize = 30_000;

/// Of [`MAX_TOOL_CONTENT_CHARS`], how many are kept from the head; the rest is the tail.
const HEAD_CHARS: usize = 20_000;

fn capped(content: String) -> String {
    capped_as(content, "the plugin's result")
}

/// `content` held to [`MAX_TOOL_CONTENT_CHARS`], its head and tail kept, the line between naming
/// `whose` result was cut (`the plugin's result`, `the MCP link's result`).
pub(crate) fn capped_as(content: String, whose: &str) -> String {
    let total = content.chars().count();
    if total <= MAX_TOOL_CONTENT_CHARS {
        return content;
    }
    let tail = MAX_TOOL_CONTENT_CHARS - HEAD_CHARS;
    let head: String = content.chars().take(HEAD_CHARS).collect();
    let end: String = content.chars().skip(total - tail).collect();
    let left_out = total - HEAD_CHARS - tail;
    format!(
        "{head}\n[… {} characters of {whose} left out: over {} characters …]\n{end}",
        crate::command::compact::thousands(left_out),
        crate::command::compact::thousands(MAX_TOOL_CONTENT_CHARS)
    )
}

fn read_card(raw: &Value) -> Result<ToolCard, String> {
    let kind = raw
        .get("kind")
        .and_then(Value::as_str)
        .ok_or("`kind` must be a string")?;
    check_card_kind(kind)?;
    let data = raw.get("data").cloned().ok_or("`data` is missing")?;
    if data.to_string().len() > MAX_CARD_DATA {
        return Err(format!("`data` is over {MAX_CARD_DATA} bytes"));
    }
    let fallback = raw
        .get("fallback")
        .and_then(Value::as_str)
        .filter(|f| !f.trim().is_empty())
        .ok_or("`fallback` must be a non-empty string")?;
    Ok(ToolCard {
        card: PluginCard {
            kind: kind.to_owned(),
            data,
        },
        fallback: fallback.chars().take(MAX_FALLBACK).collect(),
    })
}

/// One page of `tools/list`: the tools as the model will see them (wire names), the faults
/// of tools left out, and the cursor of the next page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolPage {
    /// Offered tools.
    pub tools: Vec<ToolSpec>,
    /// Why some were left out.
    pub faults: Vec<String>,
    /// `nextCursor`.
    pub next_cursor: Option<String>,
}

/// Reads a `tools/list` result for `plugin`. A tool with a bad name is left out, and so is a
/// second tool of the same name (the first is kept), since providers refuse repeated names,
/// and one whose schema is over [`MAX_TOOL_SCHEMA`]; a description over
/// [`MAX_TOOL_DESCRIPTION`] is cut. Each says so in `faults`.
pub fn tool_page(plugin: &PluginId, result: &Value) -> ToolPage {
    let mut page = ToolPage {
        next_cursor: result
            .get("nextCursor")
            .and_then(Value::as_str)
            .map(str::to_owned),
        ..Default::default()
    };
    let Some(list) = result.get("tools").and_then(Value::as_array) else {
        page.faults.push("`tools` is not a list".into());
        return page;
    };
    for tool in list {
        let Some(name) = tool.get("name").and_then(Value::as_str) else {
            page.faults.push("a tool has no name".into());
            continue;
        };
        if let Err(e) = check_tool_name(name) {
            page.faults.push(format!("tool left out: {e}"));
            continue;
        }
        let wire = tool_wire_name(plugin, name);
        // Provider APIs refuse a request whose tools repeat a name: the first one is kept.
        if page.tools.iter().any(|t| t.name == wire) {
            page.faults.push(format!("tool {name:?} is listed twice"));
            continue;
        }
        let schema = tool
            .get("inputSchema")
            .filter(|s| s.is_object())
            .cloned()
            .unwrap_or_else(|| json!({ "type": "object" }));
        if schema.to_string().len() > MAX_TOOL_SCHEMA {
            page.faults.push(format!(
                "tool {name:?} left out: its inputSchema is over {MAX_TOOL_SCHEMA} bytes"
            ));
            continue;
        }
        let description = tool
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if description.chars().count() > MAX_TOOL_DESCRIPTION {
            page.faults.push(format!(
                "tool {name:?}: its description is cut to {MAX_TOOL_DESCRIPTION} characters"
            ));
        }
        page.tools.push(ToolSpec {
            name: wire,
            description: description.chars().take(MAX_TOOL_DESCRIPTION).collect(),
            input_schema: schema,
        });
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_with_a_card() {
        let result = json!({
            "content": [{ "type": "text", "text": "Rolled 4." }, { "type": "audio" }],
            "_meta": { "papote/card": { "kind": "dice", "data": { "rolls": [4] }, "fallback": "Dice: 4" } }
        });
        let (out, fault) = tool_outcome(&result);
        assert_eq!(fault, None);
        assert_eq!(out.content, "Rolled 4.\n[audio content omitted]");
        assert!(!out.is_error);
        let card = out.card.unwrap();
        assert_eq!(card.card.kind, "dice");
        assert_eq!(card.card.data, json!({ "rolls": [4] }));
        assert_eq!(card.fallback, "Dice: 4");
    }

    #[test]
    fn an_image_item_is_decoded_with_its_saved_path() {
        let result = json!({ "content": [
            { "type": "text", "text": "The page." },
            { "type": "image", "data": "iVBORw==", "mimeType": "image/png",
              "_meta": { "papote/path": "C:/shots/page.png" } },
            { "type": "image", "data": "iVBORw==", "mimeType": "image/png" },
            { "type": "image", "data": "not base64!", "mimeType": "image/png" },
        ] });
        let (out, _) = tool_outcome(&result);
        assert_eq!(
            out.content,
            "The page.\n[image content omitted: its data is missing or not base64]"
        );
        let png_head = vec![0x89, b'P', b'N', b'G'];
        assert_eq!(
            out.images,
            [
                ReturnedImage {
                    bytes: png_head.clone(),
                    path: Some("C:/shots/page.png".into()),
                },
                ReturnedImage {
                    bytes: png_head,
                    path: None,
                },
            ]
        );
    }

    #[test]
    fn a_saved_path_longer_than_a_path_is_dropped() {
        let path_of = |len: usize| {
            let path = format!("C:/{}", "a".repeat(len - 3));
            let item = json!({ "type": "image", "data": "iVBORw==", "mimeType": "image/png",
                               "_meta": { "papote/path": path } });
            let (out, _) = tool_outcome(&json!({ "content": [item] }));
            out.images[0].path.clone()
        };
        assert_eq!(
            path_of(MAX_IMAGE_PATH).map(|p| p.chars().count()),
            Some(260)
        );
        assert_eq!(path_of(MAX_IMAGE_PATH + 1), None, "261 characters");
    }

    #[test]
    fn a_bad_card_is_dropped_and_the_result_kept() {
        for meta in [
            json!({ "kind": "Dice", "data": {}, "fallback": "x" }),
            json!({ "kind": "dice", "fallback": "x" }),
            json!({ "kind": "dice", "data": {}, "fallback": "" }),
        ] {
            let result =
                json!({ "content": [], "isError": true, "_meta": { "papote/card": meta } });
            let (out, fault) = tool_outcome(&result);
            assert!(out.is_error);
            assert!(out.card.is_none());
            assert!(fault.is_some());
        }
    }

    #[test]
    fn a_long_result_keeps_its_head_and_tail_under_the_cap() {
        let text = format!(
            "{}{}{}",
            "a".repeat(25_000),
            "b".repeat(10_000),
            "c".repeat(10_000)
        );
        let (out, _) = tool_outcome(&json!({ "content": [{ "type": "text", "text": text }] }));
        assert!(out.content.starts_with(&"a".repeat(20_000)));
        assert!(out.content.ends_with(&"c".repeat(10_000)));
        assert!(
            out.content
                .contains("[… 15,000 characters of the plugin's result left out")
        );
        assert!(out.content.chars().count() < MAX_TOOL_CONTENT_CHARS + 200);
        let at_cap = "é".repeat(MAX_TOOL_CONTENT_CHARS);
        let (out, _) = tool_outcome(&json!({ "content": [{ "type": "text", "text": at_cap }] }));
        assert_eq!(out.content.chars().count(), MAX_TOOL_CONTENT_CHARS);
    }

    #[test]
    fn tools_get_wire_names() {
        let id = PluginId::parse("demo").unwrap();
        let page = tool_page(
            &id,
            &json!({ "tools": [
                { "name": "roll_dice", "description": "Rolls.", "inputSchema": { "type": "object" } },
                { "name": "Bad.Name" }
            ], "nextCursor": "2" }),
        );
        assert_eq!(page.tools.len(), 1);
        assert_eq!(page.tools[0].name, "demo__roll_dice");
        assert_eq!(page.faults.len(), 1);
        assert_eq!(page.next_cursor.as_deref(), Some("2"));
    }

    #[test]
    fn a_huge_description_is_cut_and_a_huge_schema_left_out() {
        let id = PluginId::parse("demo").unwrap();
        let big = json!({ "type": "object", "description": "x".repeat(MAX_TOOL_SCHEMA) });
        let page = tool_page(
            &id,
            &json!({ "tools": [
                { "name": "chatty", "description": "é".repeat(MAX_TOOL_DESCRIPTION + 1) },
                { "name": "heavy", "inputSchema": big }
            ] }),
        );
        assert_eq!(page.tools.len(), 1);
        let chatty = &page.tools[0];
        assert_eq!(chatty.description.chars().count(), MAX_TOOL_DESCRIPTION);
        assert_eq!(page.faults.len(), 2, "{:?}", page.faults);
        assert!(page.faults[0].contains("description is cut"));
        assert!(page.faults[1].contains("\"heavy\" left out"));
    }
}
