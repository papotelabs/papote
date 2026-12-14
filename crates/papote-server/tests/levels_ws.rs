//! Settings › Agents › Approval levels over the socket: the levels the person has, a new one,
//! choosing it for a conversation, **Try it**, a workspace's changes, and deleting a level that
//! a conversation runs on.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::json;

#[tokio::test]
async fn the_four_built_in_levels_are_listed_and_a_new_one_is_a_copy_the_person_owns() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let listed = c.call("settings.levels", json!({})).await;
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
            json!({ "copy": "ask-large", "name": "Careful" }),
        )
        .await;
    assert_eq!(made["result"]["level"]["id"], "careful", "{made}");
    assert_eq!(made["result"]["level"]["rules"][0]["item"], "program:*");
    assert_eq!(made["result"]["level"]["rules"][0]["onceATurn"], true);
    let listed = c.call("settings.levels", json!({})).await;
    assert_eq!(listed["result"]["levels"].as_array().unwrap().len(), 5);

    // Try it: the row that answers.
    let tried = c
        .call(
            "settings.tryLevel",
            json!({ "level": "careful", "act": "program:bash" }),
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
            json!({ "level": "careful", "act": "workspace.delete:x" }),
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
            json!({ "level": "careful", "act": "program:*" }),
        )
        .await;
    assert!(glob["error"].is_object(), "an act is a value: {glob}");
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
        json!({ "copy": "never", "name": "Mine" }),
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
    let uses = c
        .call("settings.levelUses", json!({ "level": "mine" }))
        .await;
    assert_eq!(uses["result"]["conversations"], 1, "{uses}");
    let refused = c
        .call("settings.deleteLevel", json!({ "level": "never" }))
        .await;
    assert!(
        refused["error"].is_object(),
        "a built-in level stays: {refused}"
    );

    let deleted = c
        .call("settings.deleteLevel", json!({ "level": "mine" }))
        .await;
    assert_eq!(deleted["result"]["conversations"], 1, "{deleted}");
    let snap = c.resub(&format!("conversation/{conv}")).await;
    assert_eq!(
        snap["snapshot"]["conversation"]["approvalMode"],
        "important-only"
    );
}

#[tokio::test]
async fn a_workspaces_changes_show_in_its_view_and_are_reverted_with_the_level_intact() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let saved = c
        .call(
            "settings.saveLevelOverride",
            json!({ "workspace": "default", "change": {
                "level": "never",
                "added": [{ "item": "program:docker", "state": "ask" }]
            }}),
        )
        .await;
    assert_eq!(saved["result"]["change"]["level"], "never", "{saved}");
    let here = c
        .call(
            "settings.level",
            json!({ "level": "never", "workspace": "default" }),
        )
        .await;
    assert_eq!(
        here["result"]["level"]["rules"][0]["item"], "program:docker",
        "{here}"
    );
    let global = c.call("settings.level", json!({ "level": "never" })).await;
    // Papote's *Never ask* has no rules of its own: the workspace's row is not the global's.
    assert_eq!(global["result"]["level"]["rules"], json!([]), "{global}");
    let reverted = c
        .call(
            "settings.revertLevelOverride",
            json!({ "workspace": "default", "level": "never" }),
        )
        .await;
    assert_eq!(reverted["result"]["reverted"], true);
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
