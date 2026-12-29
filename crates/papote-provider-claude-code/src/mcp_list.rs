//! What `tools/list` tells Claude Code of a segment's tools, besides what every CLI is told
//! ([`papote_provider_cli_common::mcp::tool_entry`]): which definitions it loads later.
//!
//! Papote's server entry says `alwaysLoad` ([`crate::command::mcp_config`]), so a tool is
//! loaded upfront unless its entry says `"_meta": {"anthropic/alwaysLoad": false}`. Such a
//! tool is deferred: left out of the start of the request, named in a message Claude Code
//! writes itself, and loaded by the model with Claude Code's `ToolSearch` (checked on 2.1.358;
//! a `claude` that does not read the key loads the tool upfront). A segment defers the tools
//! its session did not start with ([`crate::kept`]).
//!
//! Claude Code sends the `ToolSearch` definition only when a tool is deferred, and that
//! definition is at the start of the request too. So one tool is deferred from a session's
//! first segment on ([`MORE_TOOLS`]): the first tool added later then changes nothing there.
//!
//! A segment with no tools (a title, a summary) lists none, as before.

use crate::kept::Offer;
use papote_core::provider::ToolSpec;
use papote_provider_cli_common::mcp::tool_entry;
use serde_json::{Value, json};

/// The key of a tool's `_meta` that says whether its definition is loaded upfront.
const ALWAYS_LOAD: &str = "anthropic/alwaysLoad";

/// The wire name of the tool every segment with tools lists last, always deferred. It is not
/// a tool of Papote: a call of it goes to the engine as any name the segment does not list
/// does, and gets that answer.
pub(crate) const MORE_TOOLS: &str = "papote__more_tools";

/// What the model reads of [`MORE_TOOLS`] if it loads it.
const MORE_TOOLS_DESCRIPTION: &str = "Does nothing: do not call it. It only keeps Papote's list \
    of deferred tools in place. A tool that Papote adds while this conversation runs (a plugin \
    added to the workspace, a tool added to the conversation) appears in the list of deferred \
    tools: load it with the tool search, then call it.";

/// The entries of a segment's `tools`, in their order, those of `offer.deferred` marked so;
/// then [`MORE_TOOLS`]. With tool search off (a segment with no tools), the entries alone.
pub(crate) fn listed(offer: &Offer, tools: &[ToolSpec]) -> Vec<Value> {
    if !offer.search {
        return tools.iter().map(tool_entry).collect();
    }
    let later = || json!({ (ALWAYS_LOAD): false });
    let mut entries: Vec<Value> = tools
        .iter()
        .map(|tool| {
            let mut entry = tool_entry(tool);
            if offer.deferred.contains(&tool.name) {
                entry["_meta"] = later();
            }
            entry
        })
        .collect();
    entries.push(json!({
        "name": MORE_TOOLS,
        "description": MORE_TOOLS_DESCRIPTION,
        "inputSchema": {"type": "object", "properties": {}},
        "_meta": later(),
    }));
    entries
}

#[cfg(test)]
#[path = "mcp_list_tests.rs"]
mod tests;
