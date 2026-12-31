//! Agent files over the socket: `.papote/agents/*.md` of the workspace's folder listed on
//! `workspace/<slug>/agents` (with what is ignored and why a file is not loaded), set again
//! when a file changes; offered by `conversation.choices` and Settings › Agents; a conversation
//! started with one runs on its file's model and effort.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};
use std::time::Duration;

const REVIEWER: &str = "---
name: reviewer
description: Reviews code.
model: fake/fake-small
effort: low
tools: Read, NotebookEdit
icon: search-check
color: blue
---
Review the code the person points at.
";

const BARE: &str = "---
name: bare
description: Names a Claude Code model.
model: claude-opus-4-6
---
Body.
";

fn names(agents: &Value) -> Vec<String> {
    agents
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_workspace_files_are_listed_offered_applied_and_followed() {
    let work = tempfile::tempdir().unwrap();
    let agents = work.path().join(".papote").join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(agents.join("reviewer.md"), REVIEWER).unwrap();
    std::fs::write(agents.join("bare.md"), BARE).unwrap();
    std::fs::write(agents.join("broken.md"), "---\nname: broken\n---\n").unwrap();

    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let folder = work.path().to_string_lossy().into_owned();
    let set = json!({ "workspace": "default", "settings": { "folder": folder } });
    assert!(c.call("settings.set", set).await.get("error").is_none());

    let snap = c.resub("workspace/default/agents").await;
    let listed = &snap["snapshot"]["agents"];
    assert_eq!(
        names(listed),
        vec![
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator",
            "bare",
            "broken",
            "reviewer"
        ],
        "{snap}"
    );
    assert_eq!(listed[0]["origin"], json!({ "kind": "papote" }));
    // Papote's own agent writer: no file in the workspace, its shipped file's tier and tools.
    assert_eq!(listed[1]["origin"], json!({ "kind": "papote" }), "{snap}");
    assert!(listed[1].get("path").is_none(), "{snap}");
    assert_eq!(
        listed[1]["model"],
        json!({ "kind": "tier", "tier": "best" }),
        "{snap}"
    );
    assert_eq!(listed[1]["effort"], "high", "{snap}");
    assert_eq!(listed[1]["tools"][0], "files.*", "{snap}");
    // Papote's own Settings agent, the same way.
    assert_eq!(listed[2]["origin"], json!({ "kind": "papote" }), "{snap}");
    assert_eq!(
        listed[2]["model"],
        json!({ "kind": "tier", "tier": "balanced" }),
        "{snap}"
    );
    assert_eq!(listed[2]["effort"], "low", "{snap}");
    assert_eq!(listed[2]["tools"][0], "papote.get_settings", "{snap}");
    // Papote's own workspace configurator, the same way.
    assert_eq!(listed[3]["origin"], json!({ "kind": "papote" }), "{snap}");
    assert_eq!(
        listed[3]["model"],
        json!({ "kind": "tier", "tier": "best" }),
        "{snap}"
    );
    // The two of Papote's own with no known role wear the icon their files set.
    assert_eq!(listed[2]["icon"], "settings", "{snap}");
    assert_eq!(listed[3]["icon"], "layout-dashboard", "{snap}");
    assert!(listed[0].get("icon").is_none(), "{snap}");
    assert_eq!(listed[4]["ignoredModel"], "claude-opus-4-6", "{snap}");
    assert!(listed[4].get("problem").is_none(), "{snap}");
    assert_eq!(listed[5]["problem"]["field"], "description", "{snap}");
    assert_eq!(
        listed[6],
        json!({
            "name": "reviewer",
            "description": "Reviews code.",
            "origin": { "kind": "workspace" },
            "path": ".papote/agents/reviewer.md",
            "model": { "kind": "exact", "provider": "fake", "model": "fake-small" },
            "effort": "low",
            "tools": ["files.read"],
            "disallowedTools": [],
            "ignored": [],
            "unmappedTools": ["NotebookEdit"],
            // Claude Code's own colour is no Papote colouring: dropped, the agent still loads.
            "icon": "search-check",
            "ignoredValues": [{
                "field": "color",
                "message": "“color: blue” is ignored: write fig, lagoon, sage, iris, honey or neutral.",
            }],
        })
    );

    // The chip offers the loaded ones; outside any workspace, the Assistant alone.
    let choices = c
        .call("conversation.choices", json!({ "workspace": "default" }))
        .await;
    assert_eq!(
        names(&choices["result"]["agents"]),
        vec![
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator",
            "bare",
            "reviewer"
        ]
    );
    assert_eq!(
        choices["result"]["agents"][2]["label"], "Settings",
        "{choices}"
    );
    assert_eq!(
        choices["result"]["agents"][1]["label"], "Agent writer",
        "{choices}"
    );
    let home = c.call("conversation.choices", Value::Null).await;
    assert_eq!(
        names(&home["result"]["agents"]),
        vec!["assistant"],
        "{home}"
    );

    // Settings › Agents resolves through the file; a conversation runs on it.
    let rows = c
        .call("settings.agents", json!({ "workspace": "default" }))
        .await;
    assert_eq!(rows["result"]["agents"][5]["name"], "reviewer", "{rows}");
    assert_eq!(
        rows["result"]["agents"][5]["resolved"],
        json!({ "provider": "fake", "model": "fake-small", "effort": "low" })
    );
    let created = c
        .call(
            "conversation.create",
            json!({ "workspace": "default", "choice": { "agent": "reviewer" } }),
        )
        .await;
    let conv = &created["result"]["conversation"];
    assert_eq!(
        (&conv["agent"], &conv["model"], &conv["effort"]),
        (&json!("reviewer"), &json!("fake-small"), &json!("low")),
        "{created}"
    );

    // Switching agent in the chip gives the new agent's model and effort (a bare Claude Code
    // model id in a file is a warning, so that agent runs on the usual order).
    let id = conv["id"].clone();
    let back = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "agent": "assistant" } }),
        )
        .await;
    let conv = &back["result"]["conversation"];
    assert_eq!(
        (&conv["agent"], &conv["model"], &conv["effort"]),
        (&json!("assistant"), &json!("test-model"), &json!(null)),
        "{back}"
    );
    let refused = c
        .call(
            "conversation.create",
            json!({ "workspace": "default", "choice": { "agent": "broken" } }),
        )
        .await;
    assert!(refused.get("error").is_some(), "{refused}");

    // A new file is set on the topic within the watcher's period.
    std::fs::write(
        agents.join("writer.md"),
        "---\nname: writer\ndescription: Writes.\n---\nWrite.",
    )
    .unwrap();
    let p = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let p = c.patch().await;
            if p["topic"] == "workspace/default/agents" {
                return p;
            }
        }
    })
    .await
    .expect("no patch of the agents topic");
    assert_eq!(p["ops"][0]["path"], json!(["agents"]));
    assert_eq!(
        names(&p["ops"][0]["value"]),
        vec![
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator",
            "bare",
            "broken",
            "reviewer",
            "writer"
        ]
    );
}
