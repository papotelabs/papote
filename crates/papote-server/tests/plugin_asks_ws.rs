//! A view's asks over the socket: `conversation.propose` (a conversation for the agent named,
//! its task unsent, refused for an unknown agent, a plugin not added, a folder outside the
//! workspace folder or missing, past ten a minute) and `plugin.notify` (a `notification` of kind
//! `notify` signed with the plugin's name; a link elsewhere refused; five a minute), each
//! logged in Activity; and `turn.ended` to the watchers of the workspace.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};

/// A plugin `ci` ("CI Watch"), no backend, added to `default`.
fn ci_catalog(dir: &std::path::Path) -> Catalog {
    let folder = dir.join("ci");
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = json!({ "id": "ci", "name": "CI Watch", "version": "0.1.0", "api": 1 });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn propose(extra: Value) -> Value {
    let mut p = json!({ "workspace": "default", "plugin": "ci", "agent": "assistant",
        "task": "Fix CI\nThe lint job fails." });
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

#[tokio::test]
async fn a_view_proposes_a_conversation_that_waits_unsent() {
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    let work = tmp.path().join("work");
    std::fs::create_dir_all(work.join("sub")).unwrap();
    let (port, provider) = start_with(ci_catalog(&plugins)).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let folder = work.display().to_string();
    let set = c
        .call(
            "settings.set",
            json!({ "workspace": "default", "settings": { "folder": folder } }),
        )
        .await;
    assert!(set["result"].is_object(), "{set}");

    let made = c.call("conversation.propose", propose(json!({}))).await;
    let id = made["result"]["conversation"]
        .as_str()
        .unwrap_or_else(|| panic!("{made}"))
        .to_owned();
    let snap = c.resub(&format!("conversation/{id}")).await;
    let conv = &snap["snapshot"]["conversation"];
    assert_eq!(conv["agent"], "assistant");
    assert_eq!(conv["nextMessage"], "Fix CI\nThe lint job fails.");
    assert_eq!(conv["proposedBy"], "ci");
    assert_eq!(conv["title"], "Fix CI");
    assert_eq!(conv["state"], "your-turn");
    assert_eq!(snap["snapshot"]["messages"], json!({}));
    assert!(provider.requests().is_empty(), "nothing was sent");

    let inside = work.join("sub").display().to_string();
    let made = c
        .call(
            "conversation.propose",
            propose(json!({ "workingFolder": inside, "title": "In sub" })),
        )
        .await;
    assert!(made["result"]["conversation"].is_string(), "{made}");

    // Refusals: an agent the workspace lacks, bad params, a plugin not added, a folder outside
    // or missing.
    let refused = c
        .call(
            "conversation.propose",
            propose(json!({ "agent": "nobody" })),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let refused = c
        .call("conversation.propose", propose(json!({ "task": " " })))
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let refused = c
        .call(
            "conversation.propose",
            propose(json!({ "plugin": "stranger" })),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let elsewhere = tmp.path().join("plugins").display().to_string();
    let refused = c
        .call(
            "conversation.propose",
            propose(json!({ "workingFolder": elsewhere })),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let missing = work.join("gone").display().to_string();
    let refused = c
        .call(
            "conversation.propose",
            propose(json!({ "workingFolder": missing })),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let words = refused["error"]["message"].as_str().unwrap();
    assert!(words.contains("not a folder"), "{words}");

    // Ten a minute: two made, eight more fit, the next is refused.
    for _ in 0..8 {
        let made = c.call("conversation.propose", propose(json!({}))).await;
        assert!(made["result"].is_object(), "{made}");
    }
    let refused = c.call("conversation.propose", propose(json!({}))).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let words = refused["error"]["message"].as_str().unwrap();
    assert!(words.starts_with("rate limited"), "{words}");

    let logged = c
        .call("activity.list", json!({ "workspace": "default" }))
        .await;
    let text = logged.to_string();
    assert!(
        text.contains("proposed for assistant: Fix CI"),
        "Activity: {text}"
    );
}

#[tokio::test]
async fn a_view_notifies_the_bell_five_a_minute_with_a_link_of_its_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, _) = start_with(ci_catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let note = |title: &str, link: &str| {
        json!({ "workspace": "default", "plugin": "ci", "title": title, "body": "lint",
            "action": { "label": "Open", "link": link } })
    };
    let said = c
        .call("plugin.notify", note("CI failed", "/w/default?c=c_1"))
        .await;
    assert_eq!(said["result"], json!({}), "{said}");
    let entry = c.notification("notification").await["params"].clone();
    assert_eq!(entry["kind"], "notify");
    assert_eq!(entry["title"], "CI Watch: CI failed");
    assert_eq!(entry["workspace"], "default");
    assert_eq!(entry["action"]["link"], "/w/default?c=c_1");
    assert!(entry.get("conversation").is_none(), "{entry}");

    let refused = c.call("plugin.notify", note("Out", "/w/other")).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let refused = c
        .call("plugin.notify", note("Out", "https://example.com"))
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let command = json!({ "workspace": "default", "plugin": "ci", "title": "t",
        "action": { "label": "Run", "command": "runner.restart" } });
    let refused = c.call("plugin.notify", command).await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");

    for i in 0..4 {
        let said = c
            .call("plugin.notify", note(&format!("n{i}"), "/w/default"))
            .await;
        assert_eq!(said["result"], json!({}), "{said}");
    }
    let refused = c.call("plugin.notify", note("sixth", "/w/default")).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
}

#[tokio::test]
async fn the_end_of_a_turn_is_told_to_the_workspaces_watchers() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    c.resub("workspace/default").await;
    let conv = c.create().await;
    provider.push_text("Done.");
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Go." }),
        )
        .await;
    let turn = sent["result"]["turn"].as_str().unwrap().to_owned();
    let ended = c.notification("turn.ended").await;
    assert_eq!(
        ended["params"],
        json!({ "workspace": "default", "conversation": conv, "turn": turn,
            "outcome": "completed" })
    );
}
