//! The whole instructions of two agents in a workspace with Papote's shipped plugins, bounded:
//! the Assistant, offered everything, and a read-only agent. Every agent pays for this text at
//! every step of every conversation, and it grows by small additions that each look harmless (a
//! rule, a note, a plugin's instructions), so a bound that fails is the signal to look at what
//! grew and to condense or move it (a tool's description, a plugin's guide, a condition), not to
//! raise the number without reading the text.

use super::agents::start_with;
use super::{World, world};
use crate::agent_file::{AgentFiles, AgentText};
use crate::fakes::block_on;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::parse;
use crate::provider::ToolSpec;
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use serde_json::json;
use std::sync::Arc;

/// The plugins Papote ships that a developer's workspace adds, as their manifests are now.
const SHIPPED: [&str; 17] = [
    include_str!("../../../../../plugins/browser/plugin.json"),
    include_str!("../../../../../plugins/calendar/plugin.json"),
    include_str!("../../../../../plugins/claude/plugin.json"),
    include_str!("../../../../../plugins/dashboard/plugin.json"),
    include_str!("../../../../../plugins/diagrams/plugin.json"),
    include_str!("../../../../../plugins/docker/plugin.json"),
    include_str!("../../../../../plugins/email/plugin.json"),
    include_str!("../../../../../plugins/files/plugin.json"),
    include_str!("../../../../../plugins/git/plugin.json"),
    include_str!("../../../../../plugins/mockups/plugin.json"),
    include_str!("../../../../../plugins/runner/plugin.json"),
    include_str!("../../../../../plugins/rust/plugin.json"),
    include_str!("../../../../../plugins/screenshot/plugin.json"),
    include_str!("../../../../../plugins/security/plugin.json"),
    include_str!("../../../../../plugins/terminal/plugin.json"),
    include_str!("../../../../../plugins/typescript/plugin.json"),
    include_str!("../../../../../plugins/wiki/plugin.json"),
];

/// A read-only agent: it reads files, the repository and the Rust code, and writes nothing.
const READER: &str = "---
name: reader
description: Reads the code and answers.
tools: [files.read, files.search, git.status, git.diff, git.log, rust.*, papote.guide]
---
Read the code the person points at and answer.
";

/// The most characters of the Assistant's instructions here: 12,467 on 2027-01-01 (13,307
/// before the plugins' notes were cut down and written only for an agent with their tools), with
/// the shipped rules, the Only most important level and 17 plugins.
const ASSISTANT_MAX: usize = 13_000;

/// The most characters of the read-only agent's: 3,829 on 2027-01-01 (6,947 before, when it was
/// told of every plugin).
const READER_MAX: usize = 4_200;

/// The workspace's one agent file, in a Git repository.
struct Folder;

#[async_trait::async_trait]
impl AgentFiles for Folder {
    async fn workspace_files(&self, _folder: &str) -> Vec<AgentText> {
        vec![AgentText {
            path: ".papote/agents/reader.md".into(),
            text: Ok(READER.into()),
        }]
    }

    async fn is_git_repository(&self, _folder: &str) -> bool {
        true
    }
}

/// A world on Papote's shipped levels, its workspace in a Git repository with the shipped plugins added, each
/// offering the tools its manifest lists.
fn with_shipped_plugins() -> World {
    let mut w = world();
    // Papote's own levels as shipped, as `super::shipped` reads them.
    let levels = Arc::new(crate::approval_levels::MemoryLevels::default());
    w.engine = w
        .restarted()
        .with_levels(levels)
        .with_agent_files(Arc::new(Folder));
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some("C:\\dev".into());
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();
    let manifests: Vec<_> = SHIPPED.iter().map(|text| parse(text).unwrap()).collect();
    for m in &manifests {
        let id = m.id.as_str();
        let tools = m
            .tools
            .iter()
            .map(|t| ToolSpec::new(format!("{id}__{t}"), "", json!({ "type": "object" })))
            .collect();
        w.plugins.set_plugin_tools(id, tools);
    }
    let grants: Vec<PluginGrant> = manifests
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    block_on(w.store.set_added_plugins(&w.slug, grants.clone())).unwrap();
    // The host runs them, so their tools are offered.
    crate::plugin::PluginHost::set_added(w.plugins.as_ref(), &w.slug, grants);
    w.plugins.set_found(Found {
        valid: manifests,
        refused: Default::default(),
    });
    w
}

fn system_of_next_turn(w: &World) -> String {
    w.provider.push_text("Ok.");
    w.send("Hi");
    w.provider.requests().pop().unwrap().system
}

#[test]
fn the_whole_instructions_stay_within_their_bounds() {
    let mut w = with_shipped_plugins();
    let assistant = system_of_next_turn(&w);
    start_with(&mut w, "reader");
    let reader = system_of_next_turn(&w);
    let (a, r) = (assistant.chars().count(), reader.chars().count());
    assert!(
        a <= ASSISTANT_MAX,
        "the Assistant's: {a} characters\n{assistant}"
    );
    assert!(
        r <= READER_MAX,
        "the read-only agent's: {r} characters\n{reader}"
    );
    // The reader is told of the plugins whose tools it has, and of no other.
    let at = reader.find("## Plugin notes");
    let notes = &reader[at.unwrap_or_else(|| panic!("no notes: {reader}"))..];
    for told in ["- `git`:", "- `rust`:"] {
        assert!(notes.contains(told), "{told}: {notes}");
    }
    for untold in [
        "- `runner`:",
        "- `wiki`:",
        "- `typescript`:",
        "- `mockups`:",
    ] {
        assert!(!notes.contains(untold), "{untold}: {notes}");
    }
    // It cannot stage: Git's rule on pulling is the Assistant's alone.
    let pull = "When the person asks to pull or update a branch";
    assert!(assistant.contains(pull), "{assistant}");
    assert!(!reader.contains(pull), "{reader}");
    // No shipped note is cut any more.
    for text in [&assistant, &reader] {
        assert!(!text.contains("… [end of plugin note]"), "{text}");
    }
}
