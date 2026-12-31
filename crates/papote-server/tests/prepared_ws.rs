//! Settings › Prepared conversations over the socket: `prepared.list` merging a plugin's
//! preset with the person's own, `prepared.set`, `prepared.reset` and `prepared.delete` with
//! their refusals, and the patches on the `workspace/<slug>` topic.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};

/// A plugin `asker`, no backend, shipping one preset at the `start` place whose setup names an
/// agent no workspace has.
fn asker_catalog(dir: &std::path::Path) -> Catalog {
    let folder = dir.join("asker");
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = json!({
        "id": "asker", "name": "Asker", "version": "0.1.0", "api": 1,
        "contribute": { "shell.menu": [
            { "id": "plan", "place": "start", "title": "Plan a feature", "group": "ask",
              "prepared": { "prompt": "Plan a feature for {workspace}",
                            "choice": { "agent": "asker.planner", "effort": "high" } } }
        ] }
    });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn ids(r: &Value) -> Vec<String> {
    r["result"]["presets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn presets_are_merged_set_published_reset_and_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, _) = start_with(asker_catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    assert_eq!(
        listed["result"],
        json!({
            "presets": [{
                "id": "asker.plan", "plugin": "asker", "place": "start", "places": ["start"],
                "title": "Plan a feature", "prompt": "Plan a feature for {{ fact.workspace }}",
                "syntax": "jinja", "inputs": [], "needsDialog": false, "needs": [],
                "uses": { "env": [], "papote": [], "fact": ["workspace"], "input": [] },
                "choice": { "agent": "asker.planner", "effort": "high" },
                "group": "ask", "priority": 0, "hidden": false, "edited": false,
                "missing": [{ "field": "agent", "value": "asker.planner" }]
            }],
            "gone": [],
            "wandHidden": [],
            "added": []
        }),
        "{listed}"
    );

    let snap = c.resub("workspace/default").await;
    assert_eq!(snap["snapshot"]["prepared"], json!({}), "{snap}");
    let own = json!({ "place": "start", "title": "Review", "prompt": "Review {workspace}",
                      "choice": { "effort": "low" } });
    let set = c
        .call(
            "prepared.set",
            json!({ "workspace": "default", "presets": [
                { "preset": own },
                { "id": "asker.plan", "preset": { "title": "Plan", "hidden": true } }
            ] }),
        )
        .await;
    assert_eq!(set["result"]["added"], json!(["own.1"]), "{set}");
    assert_eq!(ids(&set), ["asker.plan", "own.1"]);
    let plan = &set["result"]["presets"][0];
    assert_eq!(
        (&plan["title"], &plan["hidden"], &plan["edited"]),
        (&json!("Plan"), &json!(true), &json!(true))
    );
    assert_eq!(set["result"]["presets"][1]["plugin"], "own");
    let p = c.patch().await;
    assert_eq!(p["topic"], "workspace/default");
    let ops = p["ops"].as_array().unwrap();
    assert!(
        ops.contains(&json!({ "op": "set", "path": ["prepared", "asker.plan"],
                                  "value": { "title": "Plan", "hidden": true } })),
        "{p}"
    );
    assert!(
        ops.contains(&json!({ "op": "set", "path": ["prepared", "own.1"], "value": own })),
        "{p}"
    );

    let reset = c
        .call(
            "prepared.reset",
            json!({ "workspace": "default", "ids": ["asker.plan"] }),
        )
        .await;
    let plan = &reset["result"]["presets"][0];
    assert_eq!(
        (&plan["title"], &plan["hidden"], &plan["edited"]),
        (&json!("Plan a feature"), &json!(true), &json!(false)),
        "{reset}"
    );
    let p = c.patch().await;
    assert_eq!(p["ops"][0]["value"], json!({ "hidden": true }), "{p}");

    let deleted = c
        .call(
            "prepared.delete",
            json!({ "workspace": "default", "ids": ["own.1", "asker.plan"] }),
        )
        .await;
    assert_eq!(ids(&deleted), ["asker.plan"], "{deleted}");
    assert_eq!(deleted["result"]["presets"][0]["hidden"], false);
    let p = c.patch().await;
    assert!(
        p["ops"]
            .as_array()
            .unwrap()
            .iter()
            .all(|op| op["value"].is_null()),
        "{p}"
    );
}

#[tokio::test]
async fn malformed_changes_are_refused_and_change_nothing() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let ok = json!({ "place": "start", "title": "Plan", "prompt": "Plan" });
    let refusals = [
        (
            json!({ "workspace": "default", "presets": [{ "preset": ok }, { "preset": { "place": "start", "title": "t", "prompt": "{path}" } }] }),
            "presets[1]",
        ),
        (
            json!({ "workspace": "default", "presets": [{ "id": "nope", "preset": ok }] }),
            "preset id",
        ),
        (
            json!({ "workspace": "default", "presets": [{ "id": "files.x", "preset": { "hidden": true } }] }),
            "ships the preset files.x",
        ),
        (
            json!({ "workspace": "default", "presets": [{ "preset": { "place": "start", "title": "t", "prompt": "p", "send": true } }] }),
            "unknown field",
        ),
    ];
    for (params, why) in refusals {
        let r = c.call("prepared.set", params).await;
        assert_eq!(r["error"]["code"], -32602, "{r}");
        let m = r["error"]["message"].as_str().unwrap();
        assert!(m.contains(why), "{m:?} should say {why:?}");
    }
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    assert_eq!(listed["result"]["presets"], json!([]), "{listed}");
    let r = c
        .call(
            "prepared.reset",
            json!({ "workspace": "default", "ids": ["own.1"] }),
        )
        .await;
    assert_eq!(r["error"]["code"], -32602, "{r}");
    let r = c
        .call("prepared.list", json!({ "workspace": "ghost" }))
        .await;
    assert_eq!(r["error"]["code"], -32001, "{r}");
}

#[tokio::test]
async fn a_place_switch_is_set_listed_published_and_reset() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    c.resub("workspace/default").await;
    let set = c
        .call(
            "prepared.set",
            json!({ "workspace": "default", "presets": [
                { "id": "place:files.tree-row", "preset": { "wandHidden": true } }
            ] }),
        )
        .await;
    assert_eq!(
        set["result"]["wandHidden"],
        json!(["files.tree-row"]),
        "{set}"
    );
    assert_eq!(set["result"]["presets"], json!([]), "{set}");
    let p = c.patch().await;
    assert_eq!(p["ops"][0]["value"], json!({ "wandHidden": true }), "{p}");
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    assert_eq!(listed["result"]["wandHidden"], json!(["files.tree-row"]));
    let reset = c
        .call(
            "prepared.reset",
            json!({ "workspace": "default", "ids": ["place:files.tree-row"] }),
        )
        .await;
    assert_eq!(reset["result"]["wandHidden"], json!([]), "{reset}");
    let bad = c
        .call(
            "prepared.set",
            json!({ "workspace": "default", "presets": [
                { "id": "place:start", "preset": { "title": "x" } }
            ] }),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}
