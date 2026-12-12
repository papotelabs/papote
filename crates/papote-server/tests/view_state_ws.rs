//! A plugin's view state over the socket: `plugin.state.set` and `plugin.state.get`, `null`
//! removing a key, the limits as `-32602` in words, `-32001` for a plugin not added, the
//! isolation between plugins and workspaces, and the state gone with the plugin's removal.
//! The plugins are manifests without a backend: nothing starts.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};

fn catalog(dir: &std::path::Path) -> Catalog {
    for id in ["notes", "board"] {
        let plugin = dir.join("plugins").join(id);
        std::fs::create_dir_all(&plugin).unwrap();
        let m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
        std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    }
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn at(ws: &str, plugin: &str, extra: Value) -> Value {
    let mut p = json!({ "workspace": ws, "plugin": plugin });
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    p
}

async fn set(c: &mut Client, ws: &str, plugin: &str, key: &str, value: Value) -> Value {
    let p = at(ws, plugin, json!({ "key": key, "value": value }));
    c.call("plugin.state.set", p).await
}

async fn values(c: &mut Client, ws: &str, plugin: &str) -> Value {
    let got = c.call("plugin.state.get", at(ws, plugin, json!({}))).await;
    assert!(got.get("error").is_none(), "{got}");
    got["result"]["values"].clone()
}

/// Adds `plugin` to `ws` as the shell does: the plan, then the add with it.
async fn add(c: &mut Client, ws: &str, plugin: &str) {
    let p = json!({ "workspace": ws, "plugin": plugin });
    let plan = c.call("plugin.addPlan", p.clone()).await;
    let mut add = p;
    add["plan"] = plan["result"]["plan"].clone();
    let added = c.call("plugin.add", add).await;
    assert!(added.get("error").is_none(), "{added}");
}

#[tokio::test]
async fn view_state_is_kept_limited_isolated_and_removed_with_the_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, _) = start_with(catalog(tmp.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    // Set, read back whole or by key, and removed with null.
    let filters = json!({ "status": ["open"], "sort": "name" });
    let ok = set(&mut c, "default", "notes", "list.filters", filters.clone()).await;
    assert_eq!(ok["result"], json!({}), "{ok}");
    set(&mut c, "default", "notes", "tab", json!("board")).await;
    assert_eq!(
        values(&mut c, "default", "notes").await,
        json!({ "list.filters": filters, "tab": "board" })
    );
    let some = at("default", "notes", json!({ "keys": ["tab", "nothing"] }));
    let some = c.call("plugin.state.get", some).await;
    assert_eq!(
        some["result"]["values"],
        json!({ "tab": "board" }),
        "{some}"
    );
    set(&mut c, "default", "notes", "tab", Value::Null).await;
    assert_eq!(
        values(&mut c, "default", "notes").await,
        json!({ "list.filters": filters })
    );

    // Limits: -32602 in words, nothing written.
    let bad_key = set(&mut c, "default", "notes", "no spaces", json!(1)).await;
    assert_eq!(bad_key["error"]["code"], -32602, "{bad_key}");
    assert!(
        bad_key["error"]["message"]
            .as_str()
            .unwrap()
            .contains("1 to 64")
    );
    let big = set(
        &mut c,
        "default",
        "notes",
        "big",
        json!("x".repeat(16 * 1024)),
    )
    .await;
    assert_eq!(big["error"]["code"], -32602, "{big}");
    assert!(
        big["error"]["message"]
            .as_str()
            .unwrap()
            .contains("at most 16384")
    );
    assert!(
        values(&mut c, "default", "notes")
            .await
            .get("big")
            .is_none()
    );
    let unknown = at(
        "default",
        "notes",
        json!({ "key": "k", "value": 1, "extra": 1 }),
    );
    let unknown = c.call("plugin.state.set", unknown).await;
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");

    // Not added, or no such workspace: -32001.
    let created = c.call("workspace.create", json!({ "name": "Other" })).await;
    assert_eq!(created["result"]["workspace"]["slug"], "other", "{created}");
    let not_added = set(&mut c, "other", "notes", "tab", json!(1)).await;
    assert_eq!(not_added["error"]["code"], -32001, "{not_added}");
    assert_eq!(not_added["error"]["data"]["reason"], "not-added");
    let nowhere = c
        .call("plugin.state.get", at("nowhere", "notes", json!({})))
        .await;
    assert_eq!(nowhere["error"]["code"], -32001, "{nowhere}");

    // Each plugin and each workspace has its own.
    add(&mut c, "other", "notes").await;
    set(&mut c, "other", "notes", "tab", json!("other's")).await;
    set(&mut c, "default", "board", "tab", json!("board's")).await;
    assert_eq!(
        values(&mut c, "other", "notes").await,
        json!({ "tab": "other's" })
    );
    assert_eq!(
        values(&mut c, "default", "board").await,
        json!({ "tab": "board's" })
    );
    assert_eq!(
        values(&mut c, "default", "notes").await,
        json!({ "list.filters": filters })
    );

    // Removed, then added again: its state is gone there, kept elsewhere.
    let removed = c
        .call(
            "plugin.remove",
            json!({ "workspace": "default", "plugin": "notes" }),
        )
        .await;
    assert!(removed.get("error").is_none(), "{removed}");
    add(&mut c, "default", "notes").await;
    assert_eq!(values(&mut c, "default", "notes").await, json!({}));
    assert_eq!(
        values(&mut c, "other", "notes").await,
        json!({ "tab": "other's" })
    );
    assert_eq!(
        values(&mut c, "default", "board").await,
        json!({ "tab": "board's" })
    );
}
