//! Agent files in the engine: listed per workspace, offered by the chip, and applied to a
//! conversation run by one (its model and effort, its instructions as layer 4, its tools).

use super::{World, world};
use crate::agent_file::{AgentColor, AgentFiles, AgentOrigin, AgentText};
use crate::choice::{ChoicePatch, Effort};
use crate::fakes::block_on;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::parse;
use crate::provider::ToolSpec;
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use crate::tools::dotted_name;
use serde_json::json;
use std::sync::{Arc, Mutex};

/// The workspace's agent files, held in memory.
#[derive(Default)]
pub(super) struct Files(pub(super) Mutex<Vec<AgentText>>);

#[async_trait::async_trait]
impl AgentFiles for Files {
    async fn workspace_files(&self, folder: &str) -> Vec<AgentText> {
        assert_eq!(folder, "C:\\dev");
        self.0.lock().unwrap().clone()
    }
}

pub(super) const REVIEWER: &str = "---
name: reviewer
description: Reviews code.
model: fake/fake-model
effort: high
tools: [files.read, papote.guide]
icon: search-check
color: sage
permissionMode: plan
---
Review the code the person points at.
";

pub(super) fn file(path: &str, text: &str) -> AgentText {
    AgentText {
        path: path.into(),
        text: Ok(text.into()),
    }
}

/// A world whose workspace has a folder holding `reviewer.md` and a broken file, and the
/// plugin `git`, which lends `git.engineer`.
pub(super) fn with_agents() -> (World, Arc<Files>) {
    let mut w = world();
    let files = Arc::new(Files::default());
    *files.0.lock().unwrap() = vec![
        file(".papote/agents/reviewer.md", REVIEWER),
        file(".papote/agents/broken.md", "no header"),
    ];
    w.engine = w.restarted().with_agent_files(files.clone());
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some("C:\\dev".into());
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();
    let git = parse(
        &json!({ "id": "git", "name": "Git", "version": "1.0.0", "api": 1,
                 "agents": ["agents/*.md"] })
        .to_string(),
    )
    .unwrap();
    block_on(
        w.store
            .set_added_plugins(&w.slug, vec![PluginGrant::of(&git, Timestamp(0))]),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![git],
        refused: Default::default(),
    });
    w.plugins.set_agent_files(
        "git",
        vec![file(
            "agents/engineer.md",
            "---\nname: engineer\ndescription: Commits.\ntools: [git.*]\n---\nCommit with care.",
        )],
    );
    (w, files)
}

pub(super) fn tool(name: &str) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        description: String::new(),
        input_schema: json!({ "type": "object" }),
    }
}

/// Starts a conversation of `agent` and makes it the world's.
pub(super) fn start_with(w: &mut World, agent: &str) {
    let patch = ChoicePatch {
        agent: Some(agent.into()),
        ..Default::default()
    };
    w.conv = block_on(w.engine.create_conversation(Some(&w.slug), &patch))
        .unwrap()
        .id;
}

#[test]
fn a_workspace_lists_its_files_and_its_plugins_agents() {
    let (w, _) = with_agents();
    let snapshot = block_on(w.engine.agents_snapshot(&w.slug)).unwrap();
    let rows: Vec<(&str, bool)> = snapshot
        .agents
        .iter()
        .map(|a| (a.name.as_str(), a.loaded()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("assistant", true),
            ("papote.agent-writer", true),
            ("papote.settings", true),
            ("papote.workspace-configurator", true),
            ("broken", false),
            ("reviewer", true),
            ("git.engineer", true)
        ]
    );
    let reviewer = &snapshot.agents[5];
    assert_eq!(reviewer.ignored, vec!["permissionMode".to_owned()]);
    assert_eq!(
        (reviewer.icon.as_deref(), reviewer.color),
        (Some("search-check"), Some(AgentColor::Sage))
    );
    assert_eq!(
        snapshot.agents[6].origin,
        AgentOrigin::Plugin {
            plugin: "git".into()
        }
    );
    let options = block_on(w.engine.choice_options_in(Some(&w.slug))).unwrap();
    let names: Vec<&str> = options.agents.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Assistant",
            "Agent writer",
            "Settings",
            "Workspace configurator",
            "Reviewer",
            "Git engineer"
        ]
    );
    // Outside any workspace: the Assistant alone.
    let home = block_on(w.engine.choice_options_in(None)).unwrap();
    assert_eq!(home.agents.len(), 1);
}

#[test]
fn a_conversation_of_an_agent_runs_on_its_file() {
    let (mut w, _) = with_agents();
    start_with(&mut w, "reviewer");
    let conv = w.conversation();
    assert_eq!(conv.agent, "reviewer");
    assert_eq!(conv.effort, Some(Effort::High), "the file's effort");

    w.plugins
        .set_tools(vec![tool("files__read"), tool("git__push")]);
    w.provider.push_text("Ok.");
    w.send("Review this.");
    let request = w.provider.requests().pop().unwrap();
    assert!(
        request
            .system
            .ends_with("## Your own instructions\nReview the code the person points at."),
        "{}",
        request.system
    );
    let mut offered: Vec<String> = request.tools.iter().map(|t| dotted_name(&t.name)).collect();
    offered.sort();
    assert_eq!(
        offered,
        vec![
            "files.read",
            "papote.ask",
            "papote.confirm",
            "papote.guide",
            "papote.notify",
            // Offered to every list that does not deny it.
            "papote.request_tool"
        ]
    );
}

#[test]
fn a_tool_not_offered_to_the_agent_cannot_be_called() {
    let (mut w, _) = with_agents();
    start_with(&mut w, "git.engineer");
    w.plugins.set_tools(vec![tool("files__read")]);
    w.provider.push_tool_call("t1", "files__read", json!({}));
    w.provider.push_text("Done.");
    w.send("Read it.");
    assert!(w.plugins.calls().is_empty(), "never reached the plugin");
    let results = format!("{:?}", w.messages());
    // Named, with the way to get it: a lent agent whose list does not name `request_tool` is
    // offered it all the same.
    assert!(
        results.contains(
            "files.read exists but is not available to this conversation. papote__request_tool \
             asks the person on a card."
        ),
        "{results}"
    );
}

#[test]
fn an_agent_whose_file_went_gets_the_core_three_only() {
    let (mut w, files) = with_agents();
    start_with(&mut w, "reviewer");
    files.0.lock().unwrap().clear();
    w.provider.push_text("Ok.");
    w.send("Hi");
    let request = w.provider.requests().pop().unwrap();
    let mut offered: Vec<String> = request.tools.iter().map(|t| dotted_name(&t.name)).collect();
    offered.sort();
    assert_eq!(
        offered,
        vec!["papote.ask", "papote.confirm", "papote.notify"]
    );
    assert!(
        request.system.contains("no longer found"),
        "{}",
        request.system
    );
}

#[test]
fn list_agents_answers_the_workspace_agents_and_marks_the_current_one() {
    let (mut w, _) = with_agents();
    start_with(&mut w, "assistant");
    w.provider
        .push_tool_call("t1", "papote__list_agents", json!({}));
    w.provider
        .push_tool_call("t2", "papote__list_agents", json!({ "x": 1 }));
    w.provider.push_text("Done.");
    w.send("Which agents are there?");

    let (text, is_error) = super::confirm_notify::result_of(&w, "t1");
    assert!(!is_error, "{text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        vec![
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator",
            "broken",
            "reviewer",
            "git.engineer"
        ]
    );
    assert_eq!(rows[0]["current"], true);
    assert_eq!(rows[1]["from"], "papote");
    assert_eq!(rows[1]["model"], "tier best");
    assert!(rows[1].get("file").is_none(), "{text}");
    assert_eq!(rows[2]["from"], "papote");
    assert_eq!(rows[2]["model"], "tier balanced");
    assert_eq!(rows[2]["effort"], "low");
    assert_eq!(rows[3]["from"], "papote");
    assert_eq!(rows[3]["model"], "tier best");
    assert_eq!(rows[3]["effort"], "high");
    assert!(rows[4]["problem"].is_string(), "{text}");
    assert_eq!(rows[5]["file"], ".papote/agents/reviewer.md");
    assert_eq!(rows[5]["effort"], "high");
    assert_eq!(rows[6]["from"], "plugin git");
    assert!(
        super::confirm_notify::result_of(&w, "t2").1,
        "parameters refused"
    );
}

#[test]
fn an_agent_not_loaded_cannot_be_chosen() {
    let (w, _) = with_agents();
    let patch = ChoicePatch {
        agent: Some("broken".into()),
        ..Default::default()
    };
    assert!(block_on(w.engine.create_conversation(Some(&w.slug), &patch)).is_err());
    assert!(block_on(w.engine.choose(&w.conv, &patch)).is_err());
}

#[test]
fn an_agent_that_cannot_propose_plugins_is_not_told_of_them() {
    let (mut w, _) = with_agents();
    let git = crate::plugin::PluginHost::found(w.plugins.as_ref()).valid;
    let files =
        parse(&json!({ "id": "files", "name": "Files", "version": "1.0.0", "api": 1 }).to_string())
            .unwrap();
    w.plugins.set_found(Found {
        valid: [git, vec![files]].concat(),
        refused: Default::default(),
    });
    start_with(&mut w, "assistant");
    w.provider.push_text("Ok.");
    w.send("Hi");
    let assistant = w.provider.requests().pop().unwrap().system;
    assert!(assistant.contains("- Files (`files`)"), "{assistant}");

    start_with(&mut w, "reviewer");
    w.provider.push_text("Ok.");
    w.send("Review this.");
    let reviewer = w.provider.requests().pop().unwrap().system;
    assert!(
        !reviewer.contains(crate::instructions::PROPOSABLE_HEADING),
        "{reviewer}"
    );
}
