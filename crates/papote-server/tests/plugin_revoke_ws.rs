//! Over the WebSocket: `plugin.revoke`, the plugin settings page's "What it may touch". The
//! named entries leave the grant, the topic sets the plugin with the reduced grant, and an
//! entry no longer there, naming none, or an unknown plugin or workspace changes nothing.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, start_with};
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::Path;

const TOPIC: &str = "workspace/default/plugins";

fn write(dir: &Path) {
    let plugin = dir.join("notes");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = json!({ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1,
        "permissions": {
            "network": ["https://a.example", "https://b.example"],
            "secrets": [{ "id": "token", "label": "Token", "description": "Its API." }],
            "host": ["clipboard.write"] } });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
}

fn code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

fn revoke(plugin: &str, permissions: Value) -> Value {
    json!({ "workspace": "default", "plugin": plugin, "permissions": permissions })
}

/// The grant of `notes` in `default`, from `plugin.list`.
async fn grant(c: &mut Client) -> Value {
    let list = c
        .call("plugin.list", json!({ "workspace": "default" }))
        .await;
    list["result"]["plugins"]["notes"]["added"]["permissions"].clone()
}

#[tokio::test]
async fn revoking_takes_the_entries_out_and_sets_the_plugin_on_the_topic() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path());
    let (catalog, warnings) = Catalog::load(&[dir.path().to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (port, _provider) = start_with(catalog).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    // `start_with` adds what it finds to `default`.
    assert_eq!(
        grant(&mut c).await["network"],
        json!(["https://a.example", "https://b.example"])
    );
    let sub = c.call("sub", json!({ "topic": TOPIC })).await;
    let mut seq = sub["result"]["seq"].as_u64().unwrap();

    // One host, the secret (named by id) and the host capability go; the rest stays.
    let entries = json!({ "network": ["https://b.example"],
        "secrets": [{ "id": "token", "label": "Token", "description": "Its API." }],
        "host": ["clipboard.write"] });
    let revoked = c
        .call("plugin.revoke", revoke("notes", entries.clone()))
        .await;
    assert_eq!(
        revoked["result"],
        json!({ "restarted": false }),
        "{revoked}"
    );
    let path = json!(["plugins", "notes"]);
    let seen = c
        .patches_until(TOPIC, &mut seq, |op| op["path"] == path)
        .await;
    let set = seen
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap().clone())
        .find(|op| op["path"] == path)
        .unwrap();
    let now = &set["value"]["added"]["permissions"];
    assert_eq!(now["network"], json!(["https://a.example"]), "{set}");
    assert_eq!(now["secrets"], json!([]));
    assert_eq!(now["host"], json!([]));
    assert_eq!(
        set["value"]["host"],
        json!([]),
        "the shell's capabilities follow"
    );
    assert_eq!(grant(&mut c).await, *now);

    // The same entries again: no longer in the grant, nothing changes.
    let again = c.call("plugin.revoke", revoke("notes", entries)).await;
    assert_eq!(code(&again), -32002, "{again}");
    assert_eq!(again["error"]["data"]["reason"], "changed");
    assert_eq!(grant(&mut c).await, *now);

    // Naming nothing, a malformed entry list, a plugin not added, an unknown workspace.
    let nothing = c.call("plugin.revoke", revoke("notes", json!({}))).await;
    assert_eq!(code(&nothing), -32602, "{nothing}");
    let malformed = c
        .call("plugin.revoke", revoke("notes", json!({ "network": "x" })))
        .await;
    assert_eq!(code(&malformed), -32602, "{malformed}");
    let one = json!({ "network": ["https://a.example"] });
    let not_added = c.call("plugin.revoke", revoke("nope", one.clone())).await;
    assert_eq!(code(&not_added), -32001, "{not_added}");
    assert_eq!(not_added["error"]["data"]["reason"], "not-added");
    let mut elsewhere = revoke("notes", one);
    elsewhere["workspace"] = json!("nowhere");
    let unknown = c.call("plugin.revoke", elsewhere).await;
    assert_eq!(code(&unknown), -32001, "{unknown}");
    assert_eq!(grant(&mut c).await, *now);
}

#[tokio::test]
async fn each_revoked_entry_is_one_grant_entry_on_the_activity_topic() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path());
    let (catalog, _) = Catalog::load(&[dir.path().to_owned()]);
    let (port, _provider) = start_with(catalog).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let topic = "workspace/default/activity";
    let sub = c.call("sub", json!({ "topic": topic })).await;
    let mut seq = sub["result"]["seq"].as_u64().unwrap();

    let entries = json!({ "network": ["https://b.example"],
        "secrets": [{ "id": "token", "label": "Token", "description": "Its API." }],
        "host": ["clipboard.write"] });
    let revoked = c.call("plugin.revoke", revoke("notes", entries)).await;
    assert_eq!(revoked["result"], json!({ "restarted": false }));
    // A refused revoke (the entry is gone) logs nothing.
    let again = json!({ "network": ["https://b.example"] });
    let refused = c.call("plugin.revoke", revoke("notes", again)).await;
    assert_eq!(code(&refused), -32002);

    let last = json!(["entries", 2]);
    let seen = c
        .patches_until(topic, &mut seq, |op| op["path"] == last)
        .await;
    let values: Vec<Value> = seen
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap().clone())
        .map(|op| op["value"].clone())
        .collect();
    let got: Vec<(&str, &str)> = values
        .iter()
        .map(|v| (v["target"].as_str().unwrap(), v["reason"].as_str().unwrap()))
        .collect();
    assert_eq!(
        got,
        [
            ("https://b.example", "network"),
            ("token", "secrets"),
            ("clipboard.write", "host"),
        ]
    );
    for v in &values {
        assert_eq!(v["interface"], "grant");
        assert_eq!(v["outcome"], "revoked");
        assert_eq!(v["plugin"], "notes");
    }

    // Persisted and filterable like any entry.
    let listed = c
        .call(
            "activity.list",
            json!({ "workspace": "default", "outcome": "revoked" }),
        )
        .await;
    assert_eq!(listed["result"]["entries"].as_array().unwrap().len(), 3);
    let usage = c
        .call(
            "activity.usage",
            json!({ "workspace": "default", "window": "all" }),
        )
        .await;
    assert_eq!(
        usage["result"]["plugins"],
        json!([]),
        "grant entries are not uses"
    );
}
