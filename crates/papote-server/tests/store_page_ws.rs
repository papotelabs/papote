//! `plugin.details` and `plugin.asset` over the WebSocket, with the host crate's fixture plugins
//! (`roller` requires `facer`): the store page's data, instance-wide (no workspace), and images
//! served only when the manifest declares them.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::*;
use papote_plugin_host::Catalog;
use serde_json::json;
use std::path::PathBuf;

fn plugins_dir() -> PathBuf {
    lab_plugins()
}

#[tokio::test]
async fn the_store_page_of_the_roller_plugin() {
    let (catalog, warnings) = Catalog::load(&[plugins_dir()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (port, _) = start_with(catalog).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    // The cards' fields are in the plugins topic.
    let sub = c
        .call("sub", json!({ "topic": "workspace/default/plugins" }))
        .await;
    let roller = &sub["result"]["snapshot"]["plugins"]["roller"];
    assert_eq!(roller["category"], "Examples");
    assert_eq!(roller["logo"], "logo.svg");
    assert_eq!(roller["publisher"]["name"], "Papote");
    assert_eq!(roller["warnings"], json!([]), "{roller}");
    assert!(roller["keywords"].as_array().unwrap().len() > 1);

    let d = c
        .call("plugin.details", json!({ "plugin": "roller" }))
        .await;
    let d = &d["result"]["details"];
    assert_eq!(d["id"], "roller");
    assert_eq!(d["api"], 1);
    assert_eq!(d["license"], "MIT");
    assert!(d["about"].as_str().unwrap().contains("![The Dice tab]"));
    assert_eq!(d["aboutImages"], json!(["screenshots/tab.png"]));
    assert_eq!(d["screenshots"].as_array().unwrap().len(), 2);
    // The version installed is the one facer's own manifest says, read here so a change of it
    // does not break the test; the range is the roller's and must still be satisfied.
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(plugins_dir().join("facer").join("plugin.json")).unwrap(),
    )
    .unwrap();
    let installed = manifest["version"].as_str().unwrap();
    assert!(
        installed.starts_with("1."),
        "inside >=1.0.0 <2.0.0: {installed}"
    );
    assert_eq!(
        d["requires"][0],
        json!({ "plugin": "facer", "range": ">=1.0.0 <2.0.0", "installed": true,
                "name": "Facer", "version": installed, "satisfied": true })
    );
    // A wasm component: it reads the workspace folder and runs no program.
    let permissions = &d["permissions"];
    assert_eq!(permissions["files"]["read"], json!(["${workspace}"]));
    assert_eq!(permissions["files"]["write"], json!([]));
    assert_eq!(permissions["programs"]["always"], json!([]));
    assert_eq!(permissions["network"], json!([]));
    assert_eq!(d["adds"]["tools"], json!(["roll_dice", "probe_sandbox"]));
    assert_eq!(d["adds"]["slots"][0]["slot"], "conversation.card");
    assert_eq!(d["warnings"], json!([]));
    let facer = c.call("plugin.details", json!({ "plugin": "facer" })).await;
    assert_eq!(
        facer["result"]["details"]["requiredBy"],
        json!([{ "plugin": "roller", "name": "Roller", "range": ">=1.0.0 <2.0.0" }])
    );

    let logo = c
        .call(
            "plugin.asset",
            json!({ "plugin": "roller", "path": "logo.svg" }),
        )
        .await;
    assert_eq!(logo["result"]["mime"], "image/svg+xml");
    let bytes = STANDARD
        .decode(logo["result"]["data"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        bytes,
        std::fs::read(plugins_dir().join("roller/logo.svg")).unwrap()
    );
    let shot = c
        .call(
            "plugin.asset",
            json!({ "plugin": "roller", "path": "screenshots/card.png" }),
        )
        .await;
    assert_eq!(shot["result"]["mime"], "image/png");

    for path in [
        "plugin.json",
        "backend.wasm",
        "../facer/plugin.json",
        "views/tab.js",
    ] {
        let r = c
            .call("plugin.asset", json!({ "plugin": "roller", "path": path }))
            .await;
        assert_eq!(r["error"]["code"], -32001, "{path}: {r}");
    }
    let r = c.call("plugin.details", json!({ "plugin": "nope" })).await;
    assert_eq!(r["error"]["code"], -32001);
    let r = c
        .call(
            "plugin.details",
            json!({ "plugin": "roller", "workspace": "default" }),
        )
        .await;
    // A workspace only adds how its programs stood there: none, as roller is not added there.
    assert_eq!(r["result"]["details"]["id"], "roller", "{r}");
    assert_eq!(r["result"]["details"]["programChecks"], json!([]));
    let r = c.call("plugin.asset", json!({ "plugin": "roller" })).await;
    assert_eq!(r["error"]["code"], -32602);
}
