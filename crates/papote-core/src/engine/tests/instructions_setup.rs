//! The instructions follow the step's setup and the conversation's level, never a message: a
//! block on Git or on a plugin is written where it holds, an agent with few tools reads no
//! sentence about a tool it lacks, a called agent reads its caller's level, and a change of
//! level changes the Permissions section and no other.

use super::agents::{start_with, with_agents};
use super::call_agent::{call, world_with_helper};
use super::{World, shipped, world};
use crate::agent_file::{AgentFiles, AgentText};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::fakes::block_on;
use crate::plugin::added::{Found, PluginGrant};
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use serde_json::json;
use std::sync::Arc;

fn system_of_next_turn(w: &World) -> String {
    w.provider.push_text("Ok.");
    w.send("Hi");
    w.provider.requests().pop().unwrap().system
}

fn choose(w: &World, mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

/// `system` cut at each `## ` heading line, the text before the first included.
fn sections(system: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in system.lines() {
        if line.starts_with("## ") {
            out.push(String::new());
        }
        let last = out.last_mut().unwrap();
        last.push_str(line);
        last.push('\n');
    }
    out
}

#[test]
fn a_change_of_level_changes_the_permissions_section_and_no_other() {
    let w = shipped();
    let before = system_of_next_turn(&w);
    assert_eq!(
        before,
        system_of_next_turn(&w),
        "the same setup, byte for byte"
    );
    choose(&w, ApprovalMode::Never);
    let after = system_of_next_turn(&w);
    let (was, is) = (sections(&before), sections(&after));
    assert_eq!(was.len(), is.len(), "{after}");
    for (was, is) in was.iter().zip(&is) {
        if was.starts_with("## Permissions") {
            assert!(
                was.contains("Your approval level is \"Only most important\"."),
                "{was}"
            );
            assert!(is.contains("Your approval level is \"Never ask\"."), "{is}");
        } else {
            assert_eq!(was, is);
        }
    }
}

/// The workspace's agent files, none, and whether its folder is a Git repository.
struct GitFolder(bool);

#[async_trait::async_trait]
impl AgentFiles for GitFolder {
    async fn workspace_files(&self, _folder: &str) -> Vec<AgentText> {
        Vec::new()
    }

    async fn is_git_repository(&self, folder: &str) -> bool {
        assert_eq!(folder, "C:\\dev");
        self.0
    }
}

const RULES: &str = "Rules.\n\n<!-- when git -->\nPull first.\n<!-- end -->\n\n\
<!-- when plugin:wiki -->\nWrite pages.\n<!-- end -->";

fn world_with_rules(git: bool) -> World {
    let mut w = world();
    w.engine = w
        .restarted_with_rules(RULES)
        .with_agent_files(Arc::new(GitFolder(git)));
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some("C:\\dev".into());
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();
    w
}

#[test]
fn a_block_on_git_is_written_only_in_a_git_repository() {
    let git = system_of_next_turn(&world_with_rules(true));
    assert!(
        git.starts_with("Rules.\n\nPull first.\n\n## Permissions\n"),
        "{git}"
    );
    let plain = system_of_next_turn(&world_with_rules(false));
    assert!(plain.starts_with("Rules.\n\n## Permissions\n"), "{plain}");
    assert!(!plain.contains("Pull first."), "{plain}");
}

#[test]
fn a_block_on_a_plugin_is_written_once_it_is_added() {
    let w = world_with_rules(false);
    assert!(!system_of_next_turn(&w).contains("Write pages."));
    let wiki = crate::plugin::manifest::parse(
        &json!({ "id": "wiki", "name": "Wiki", "version": "1.0.0", "api": 1 }).to_string(),
    )
    .unwrap();
    let grants = vec![PluginGrant::of(&wiki, Timestamp(0))];
    block_on(w.store.set_added_plugins(&w.slug, grants)).unwrap();
    w.plugins.set_found(Found {
        valid: vec![wiki],
        refused: Default::default(),
    });
    let added = system_of_next_turn(&w);
    assert!(
        added.starts_with("Rules.\n\nWrite pages.\n\n## Permissions\n"),
        "{added}"
    );
}

/// The reviewer lists `files.read` and `papote.guide` (and is offered `papote.request_tool`,
/// as every agent is): no sentence about a tool it lacks is written for it.
#[test]
fn an_agent_with_few_tools_reads_only_what_its_tools_need() {
    let (mut w, _) = with_agents();
    start_with(&mut w, "reviewer");
    let system = system_of_next_turn(&w);
    assert!(system.contains("papote__request_tool adds it"), "{system}");
    for left_out in [
        "their setup is at fault",
        "When a plugin lacks an item, request that exact item",
        "before writing or changing a plugin",
        "## Plugins you can propose",
    ] {
        assert!(!system.contains(left_out), "{left_out}: {system}");
    }
    assert!(system.contains("Never work around a refusal"), "{system}");
    let (mut full, _) = with_agents();
    start_with(&mut full, "assistant");
    let assistant = system_of_next_turn(&full);
    assert!(
        system.len() + 2_000 < assistant.len(),
        "{} of {}",
        system.len(),
        assistant.len()
    );
}

/// A called agent's acts are judged by its caller's level, and it reads that level.
#[test]
fn a_called_agent_reads_its_callers_level() {
    let w = world_with_helper(false);
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("reviewer", "Review main.rs.", "nested"),
    );
    w.provider.push_text("Looks fine.");
    w.provider.push_text("Done.");
    w.send("Get main.rs reviewed.");
    let requests = w.provider.requests();
    let (caller, called) = (&requests[0].system, &requests[1].system);
    assert!(
        called.ends_with("## Your own instructions\nReview the code the person points at."),
        "{called}"
    );
    for system in [caller, called] {
        assert!(
            system.contains("Your approval level is \"Never ask\". Every act runs with no card."),
            "{system}"
        );
    }
}
