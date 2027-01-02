//! The links' tools as one turn sees them (wiki: External MCP servers › The tool list, Frozen
//! for the turn). Taken at the turn's start and kept for all its steps, so a list that changes
//! mid-turn changes neither the prompt (the provider's cache) nor what a call reaches.

use super::id::LinkId;
use super::record::{Link, LinkTool};
use super::text::mark_link_description;
use super::tool_name::wire_tool_name;
use crate::permission_items::Size;
use crate::provider::ToolSpec;
use std::collections::BTreeSet;

/// The links on in a workspace whose tools a turn offers: each connected, with only its
/// offered tools ([`LinkTool::offered`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkSnapshot {
    links: Vec<SnapshotLink>,
}

#[derive(Debug, Clone, PartialEq)]
struct SnapshotLink {
    link: Link,
    allowed_tools: BTreeSet<String>,
    /// Its tools held back for the person's review (not approved: new or changed), never
    /// offered: kept so a call of one is told why rather than `unknown tool`.
    held: Vec<LinkTool>,
}

/// A tool a call names, found in the snapshot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoundTool<'a> {
    /// Its link, as the turn took it.
    pub link: &'a Link,
    /// The tool: its server name is what the call sends.
    pub tool: &'a LinkTool,
    /// The person allowed it to run without asking in this workspace.
    pub allowed: bool,
}

impl LinkSnapshot {
    /// Keeps `link` in the snapshot, with only its offered tools; `allowed_tools` are the ones
    /// that run without asking in the workspace.
    pub(super) fn push(&mut self, mut link: Link, allowed_tools: BTreeSet<String>) {
        let (offered, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut link.tools)
            .into_iter()
            .partition(LinkTool::offered);
        link.tools = offered;
        self.links.push(SnapshotLink {
            link,
            allowed_tools,
            held: rest.into_iter().filter(|t| !t.approved).collect(),
        });
    }

    /// The tool `dotted` (`acme.export`) names when its link holds it back for the person's
    /// review (wiki: External MCP servers › Review before use): the link as the turn took it,
    /// and the tool. `None` when it is offered, off by the person's choice, or not listed.
    pub fn held_back(&self, dotted: &str) -> Option<(&Link, &LinkTool)> {
        let (link, tool) = dotted.split_once('.')?;
        let entry = self.links.iter().find(|l| l.link.id.as_str() == link)?;
        let held = entry.held.iter().find(|t| t.name == tool)?;
        Some((&entry.link, held))
    }

    /// The links it holds, each with only its offered tools.
    pub fn links(&self) -> impl Iterator<Item = &Link> {
        self.links.iter().map(|l| &l.link)
    }

    /// The ids of the links it holds.
    pub fn link_ids(&self) -> impl Iterator<Item = &LinkId> {
        self.links.iter().map(|l| &l.link.id)
    }

    /// Whether it holds the link `id`: a name whose first part is one is a link tool's.
    pub fn has_link(&self, id: &str) -> bool {
        self.links.iter().any(|l| l.link.id.as_str() == id)
    }

    /// The tools to offer the model: wire names (`acme__search`), descriptions marked as an
    /// outside server's words, in the order of the links and of each server's list.
    pub fn specs(&self) -> Vec<ToolSpec> {
        self.links
            .iter()
            .flat_map(|l| {
                l.link.tools.iter().map(|t| {
                    ToolSpec::new(
                        wire_tool_name(&l.link.id, &t.name),
                        mark_link_description(&l.link.id, &t.description),
                        t.input_schema.clone(),
                    )
                })
            })
            .collect()
    }

    /// The tool `dotted` (`acme.search`) names; `None` when no link of the snapshot offers it,
    /// which the engine answers `unknown tool`, as for a tool an agent's file filters.
    pub fn find(&self, dotted: &str) -> Option<FoundTool<'_>> {
        let (link, tool) = dotted.split_once('.')?;
        let entry = self.links.iter().find(|l| l.link.id.as_str() == link)?;
        Some(FoundTool {
            link: &entry.link,
            tool: entry.link.offered_tool(tool)?,
            allowed: entry.allowed_tools.contains(tool),
        })
    }

    /// The size of the tool `dotted`, the person's, for the approval level; `None` when the
    /// snapshot does not offer it.
    pub fn size(&self, dotted: &str) -> Option<Size> {
        self.find(dotted).map(|f| f.tool.size)
    }
}
