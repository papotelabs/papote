//! Reading an outside server's `tools/list` (wiki: External MCP servers › The tool list): the
//! pages read into [`ServerTool`]s under the plugin limits, then merged with what the person
//! decided of the last list into the link's [`LinkTool`]s.
//!
//! A tool's description and schema are hashed: one the server changes after the person
//! approved it loses its approval and is not offered until they review it.

use super::mcp_header::header_params;
use super::record::{Era, LinkProtocol, LinkTool, ToolHints};
use super::tool_name::offered_names;
use crate::permission_items::Size;
use crate::plugin::mcp::{MAX_TOOL_DESCRIPTION, MAX_TOOL_SCHEMA};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// Most tools read from one server; the rest are left out, and the page says so.
pub const MAX_LINK_TOOLS: usize = 100;
/// Most pages of `tools/list` read.
pub const MAX_LIST_PAGES: usize = 10;

/// A tool as the server lists it, its limits applied.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerTool {
    /// Its `name`, as the server writes it.
    pub server_name: String,
    /// Its `title`.
    pub title: Option<String>,
    /// Its `description`, cut to [`MAX_TOOL_DESCRIPTION`] characters.
    pub description: String,
    /// Its `inputSchema`.
    pub input_schema: Value,
    /// Its `annotations`.
    pub hints: ToolHints,
    /// [`tool_hash`] of the description and schema.
    pub hash: String,
}

/// The pages of one reading, gathered: [`ToolListing::add_page`] each, in order, while it
/// answers `Some(cursor)`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolListing {
    /// The tools kept, in the server's order.
    pub tools: Vec<ServerTool>,
    /// Why some were left out or cut, shown on the settings page.
    pub faults: Vec<String>,
    pages: usize,
    /// The server speaks the modern era: a tool whose `x-mcp-header` breaks the spec's rules
    /// is left out ([`header_params`]). The legacy era has no such annotation.
    modern: bool,
}

impl ToolListing {
    /// A reading of a server that speaks `protocol` (the one the link remembers): a modern
    /// server's tools are held to the `x-mcp-header` rules as well.
    pub fn for_protocol(protocol: Option<&LinkProtocol>) -> Self {
        Self {
            modern: protocol.is_some_and(|p| p.era == Era::Modern),
            ..Self::default()
        }
    }

    /// Adds one `tools/list` result. Answers the cursor of the next page to read, or `None` when
    /// the list ended or a limit ([`MAX_LIST_PAGES`], [`MAX_LINK_TOOLS`]) was reached, with a
    /// fault that says so.
    pub fn add_page(&mut self, result: &Value) -> Option<String> {
        self.pages += 1;
        let Some(list) = result.get("tools").and_then(Value::as_array) else {
            self.faults.push("`tools` is not a list".into());
            return None;
        };
        for tool in list {
            if self.tools.len() >= MAX_LINK_TOOLS {
                self.faults.push(format!(
                    "the server lists more than {MAX_LINK_TOOLS} tools: the rest are left out"
                ));
                return None;
            }
            if let Some(tool) = self.read_tool(tool) {
                self.tools.push(tool);
            }
        }
        let next = result.get("nextCursor").and_then(Value::as_str)?;
        if self.pages >= MAX_LIST_PAGES {
            self.faults.push(format!(
                "the server's list runs past {MAX_LIST_PAGES} pages: the rest are left out"
            ));
            return None;
        }
        Some(next.to_owned())
    }

    fn read_tool(&mut self, tool: &Value) -> Option<ServerTool> {
        let Some(name) = tool
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
        else {
            self.faults.push("a tool has no name".into());
            return None;
        };
        if self.tools.iter().any(|t| t.server_name == name) {
            self.faults.push(format!("tool {name:?} is listed twice"));
            return None;
        }
        let schema = tool
            .get("inputSchema")
            .filter(|s| s.get("type").and_then(Value::as_str) == Some("object"));
        let Some(schema) = schema else {
            self.faults.push(format!(
                "tool {name:?} left out: its inputSchema is not an object schema"
            ));
            return None;
        };
        if schema.to_string().len() > MAX_TOOL_SCHEMA {
            self.faults.push(format!(
                "tool {name:?} left out: its inputSchema is over {MAX_TOOL_SCHEMA} bytes"
            ));
            return None;
        }
        if self.modern
            && let Err(why) = header_params(schema)
        {
            self.faults.push(format!("tool {name:?} left out: {why}"));
            return None;
        }
        let full = tool
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if full.chars().count() > MAX_TOOL_DESCRIPTION {
            self.faults.push(format!(
                "tool {name:?}: its description is cut to {MAX_TOOL_DESCRIPTION} characters"
            ));
        }
        let description: String = full.chars().take(MAX_TOOL_DESCRIPTION).collect();
        Some(ServerTool {
            server_name: name.to_owned(),
            title: tool.get("title").and_then(Value::as_str).map(str::to_owned),
            hash: tool_hash(&description, schema),
            description,
            input_schema: schema.clone(),
            hints: read_hints(tool.get("annotations")),
        })
    }
}

fn read_hints(annotations: Option<&Value>) -> ToolHints {
    let hint = |key: &str| {
        annotations
            .and_then(|a| a.get(key))
            .and_then(Value::as_bool)
    };
    ToolHints {
        read_only: hint("readOnlyHint"),
        destructive: hint("destructiveHint"),
        idempotent: hint("idempotentHint"),
        open_world: hint("openWorldHint"),
    }
}

/// The lowercase hex SHA-256 of a tool's description and schema, its JSON written with every
/// object's keys sorted, so the same tool hashes the same whatever order the server wrote it in
/// and whatever `serde_json`'s map order is.
pub fn tool_hash(description: &str, input_schema: &Value) -> String {
    let mut text = String::new();
    canonical(
        &json!({ "description": description, "inputSchema": input_schema }),
        &mut text,
    );
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            out.push('{');
            for (i, (key, item)) in sorted.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                canonical(item, out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(item, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}

/// The link's tools after a reading: `read`, in the server's order, each named
/// ([`offered_names`]) and carrying what the person decided of the same server name in
/// `previous`. A tool kept unchanged keeps its switch, approval and size; one whose hash
/// changed keeps its switch and size but loses its approval; a new one is off, unapproved and
/// medium. A tool the server no longer lists is dropped.
pub fn merge_tools(previous: &[LinkTool], read: Vec<ServerTool>) -> Vec<LinkTool> {
    let before: BTreeMap<&str, &LinkTool> = previous
        .iter()
        .map(|t| (t.server_name.as_str(), t))
        .collect();
    let kept: BTreeMap<String, String> = previous
        .iter()
        .filter(|t| t.on)
        .map(|t| (t.server_name.clone(), t.name.clone()))
        .collect();
    let names = offered_names(read.iter().map(|t| t.server_name.as_str()), &kept);
    read.into_iter()
        .map(|tool| {
            let old = before.get(tool.server_name.as_str());
            let name = names
                .get(&tool.server_name)
                .cloned()
                .unwrap_or_else(|| super::tool_name::safe_tool_name(&tool.server_name));
            LinkTool {
                approved: old.is_some_and(|o| o.approved && o.hash == tool.hash),
                on: old.is_some_and(|o| o.on),
                size: old.map_or(Size::Medium, |o| o.size),
                server_name: tool.server_name,
                name,
                title: tool.title,
                description: tool.description,
                input_schema: tool.input_schema,
                hints: tool.hints,
                hash: tool.hash,
            }
        })
        .collect()
}

/// The offered names whose **Always allow** a reading takes away (wiki: External MCP servers ›
/// Approval: changed or new tools lose their approval and their Always allow): every name of
/// `previous` or `merged` except a tool's that kept its server name, its offered name and its
/// hash. So a changed tool, a new one, one the server dropped and one whose offered name moved
/// to another tool all lose it; an allowance never outlives the text the person saw.
pub fn lost_allowances(previous: &[LinkTool], merged: &[LinkTool]) -> Vec<String> {
    let unchanged = |name: &str| {
        let before = previous.iter().find(|t| t.name == name);
        let after = merged.iter().find(|t| t.name == name);
        matches!((before, after), (Some(b), Some(a))
            if b.server_name == a.server_name && b.hash == a.hash)
    };
    let names: std::collections::BTreeSet<&str> = previous
        .iter()
        .chain(merged)
        .map(|t| t.name.as_str())
        .collect();
    names
        .into_iter()
        .filter(|n| !unchanged(n))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
#[path = "tool_list_tests.rs"]
mod tests;
