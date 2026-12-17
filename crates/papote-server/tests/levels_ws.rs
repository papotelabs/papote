//! Settings › Agents & models › Approval levels over the socket: a workspace's levels, a new one,
//! choosing it for a conversation, **Try it**, the Always deny list, the template apart from
//! the workspace, and deleting a level that a conversation runs on.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::{Value, json};

/// The scope of the test server's workspace.
fn here() -> Value {
    json!({ "workspace": "default" })
}

#[tokio::test]
async fn the_four_built_in_levels_are_listed_and_a_new_one_is_a_copy_the_person_owns() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let listed = c.call("settings.levels", json!({ "scope": here() })).await;
    let ids: Vec<&str> = listed["result"]["levels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["ask-every", "ask-large", "important-only", "never"],
        "{listed}"
    );

    let made = c
        .call(
            "settings.newLevel",
            json!({ "scope": here(), "copy": "ask-large", "name": "Careful" }),
        )
        .await;
    assert_eq!(made["result"]["level"]["id"], "careful", "{made}");
    assert_eq!(made["result"]["level"]["rules"][0]["item"], "program:*");
    assert_eq!(made["result"]["level"]["rules"][0]["onceATurn"], true);
    let listed = c.call("settings.levels", json!({ "scope": here() })).await;
    assert_eq!(listed["result"]["levels"].as_array().unwrap().len(), 5);
    // The template has none of the workspace's own.
    let template = c
        .call("settings.levels", json!({ "scope": "template" }))
        .await;
    assert_eq!(template["result"]["levels"].as_array().unwrap().len(), 4);

    // Try it: the row that answers.
    let tried = c
        .call(
            "settings.tryLevel",
            json!({ "scope": here(), "level": "careful", "act": "program:bash" }),
        )
        .await;
    assert_eq!(tried["result"]["state"], "ask", "{tried}");
    assert_eq!(tried["result"]["onceATurn"], true);
    assert_eq!(
        tried["result"]["matched"],
        json!({ "row": "rule", "index": 0 })
    );
    let tried = c
        .call(
            "settings.tryLevel",
            json!({ "scope": here(), "level": "careful", "act": "workspace.delete:x" }),
        )
        .await;
    assert_eq!(
        tried["result"]["matched"],
        json!({ "row": "locked", "index": 1 }),
        "{tried}"
    );
    let glob = c
        .call(
            "settings.tryLevel",
            json!({ "scope": here(), "level": "careful", "act": "program:*" }),
        )
        .await;
    assert!(glob["error"].is_object(), "an act is a value: {glob}");
    let nowhere = c
        .call(
            "settings.levels",
            json!({ "scope": { "workspace": "nowhere" } }),
        )
        .await;
    assert!(nowhere["error"].is_object(), "no such workspace: {nowhere}");
}

#[tokio::test]
async fn a_conversation_runs_on_a_level_and_deleting_it_moves_the_conversation() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    let ghost = c
        .call(
            "conversation.choose",
            json!({ "conversation": conv, "choice": { "approvalMode": "ghost" } }),
        )
        .await;
    assert!(ghost["error"].is_object(), "no such level: {ghost}");

    c.call(
        "settings.newLevel",
        json!({ "scope": here(), "copy": "never", "name": "Mine" }),
    )
    .await;
    let chosen = c
        .call(
            "conversation.choose",
            json!({ "conversation": conv, "choice": { "approvalMode": "mine" } }),
        )
        .await;
    assert_eq!(
        chosen["result"]["conversation"]["approvalMode"], "mine",
        "{chosen}"
    );
    let mine = json!({ "scope": here(), "level": "mine" });
    let uses = c.call("settings.levelUses", mine.clone()).await;
    assert_eq!(uses["result"]["conversations"], 1, "{uses}");
    let refused = c
        .call(
            "settings.deleteLevel",
            json!({ "scope": here(), "level": "never" }),
        )
        .await;
    assert!(
        refused["error"].is_object(),
        "a built-in level stays: {refused}"
    );

    let deleted = c.call("settings.deleteLevel", mine).await;
    assert_eq!(deleted["result"]["conversations"], 1, "{deleted}");
    let snap = c.resub(&format!("conversation/{conv}")).await;
    assert_eq!(
        snap["snapshot"]["conversation"]["approvalMode"],
        "important-only"
    );
}

#[tokio::test]
async fn the_always_deny_list_answers_first_in_its_workspace_only() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let saved = c
        .call(
            "settings.saveAlwaysDeny",
            json!({ "scope": here(),
                "items": ["program:docker", "network:https://*.example.com", "program:docker"] }),
        )
        .await;
    assert_eq!(
        saved["result"]["items"],
        json!(["program:docker", "network:https://*.example.com"]),
        "{saved}"
    );
    let read = c
        .call("settings.alwaysDeny", json!({ "scope": here() }))
        .await;
    assert_eq!(read["result"], saved["result"]);
    let tried = c
        .call(
            "settings.tryLevel",
            json!({ "scope": here(), "level": "never", "act": "program:docker" }),
        )
        .await;
    assert_eq!(tried["result"]["state"], "deny", "{tried}");
    assert_eq!(
        tried["result"]["matched"],
        json!({ "row": "always-deny", "index": 0 })
    );
    // The template's list is its own.
    let template = c
        .call("settings.alwaysDeny", json!({ "scope": "template" }))
        .await;
    assert_eq!(template["result"]["items"], json!([]), "{template}");
    let tried = c
        .call(
            "settings.tryLevel",
            json!({ "scope": "template", "level": "never", "act": "program:docker" }),
        )
        .await;
    assert_eq!(tried["result"]["state"], "allow", "{tried}");
    let bad = c
        .call(
            "settings.saveAlwaysDeny",
            json!({ "scope": here(), "items": ["docker"] }),
        )
        .await;
    assert!(bad["error"].is_object(), "not an item: {bad}");
    // The overlay methods are gone.
    let gone = c
        .call(
            "settings.saveLevelOverride",
            json!({ "workspace": "default", "change": { "level": "never" } }),
        )
        .await;
    assert!(gone["error"].is_object(), "{gone}");
}

#[tokio::test]
async fn the_risk_sizes_table_is_edited_whole_and_reset_to_papotes_rows() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let first = c.call("settings.riskSizes", json!({})).await;
    let shipped = first["result"]["shipped"].as_array().unwrap().clone();
    assert_eq!(first["result"]["rows"].as_array().unwrap(), &shipped);
    assert!(
        shipped
            .iter()
            .any(|r| r["item"] == "program:docker" && r["size"] == "large"),
        "{first}"
    );

    // Docker lowered to medium, and a row of the person's own added.
    let mut rows: Vec<_> = shipped
        .into_iter()
        .filter(|r| r["item"] != "program:docker")
        .collect();
    rows.push(json!({ "item": "program:docker", "size": "medium" }));
    rows.push(json!({ "item": "network:https://*.example.org", "size": "medium" }));
    let saved = c
        .call("settings.saveRiskSizes", json!({ "rows": rows }))
        .await;
    let kept = saved["result"]["rows"].as_array().unwrap();
    assert!(
        kept.iter()
            .any(|r| r["item"] == "program:docker" && r["size"] == "medium"),
        "{saved}"
    );
    let again = c.call("settings.riskSizes", json!({})).await;
    assert_eq!(again["result"]["rows"], saved["result"]["rows"]);

    // A grant takes the size of what it wraps (a tool row overrides its plugin's size), and a
    // row twice is refused.
    for bad in [
        json!([{ "item": "plugin.grant:git:program:git", "size": "large" }]),
        json!([
            { "item": "program:git", "size": "large" },
            { "item": "program:git", "size": "small" }
        ]),
    ] {
        let refused = c
            .call("settings.saveRiskSizes", json!({ "rows": bad }))
            .await;
        assert!(refused["error"].is_object(), "{refused}");
    }

    let reset = c.call("settings.resetRiskSizes", json!({})).await;
    assert_eq!(
        reset["result"]["rows"], reset["result"]["shipped"],
        "{reset}"
    );
}
