//! Over the WebSocket: **Reload** (`plugin.reload`) of a plugin rebuilt in its folder, the
//! `plugin.reloaded` notification every window gets, and `plugin.grantNew` for what the new
//! manifest asks for beyond the grant.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, start_with};
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::Path;

fn write(dir: &Path, version: &str, network: &[&str]) {
    let plugin = dir.join("notes");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = json!({ "id": "notes", "name": "Notes", "version": version, "api": 1,
        "permissions": { "network": network } });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c
}

fn code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

#[tokio::test]
async fn a_reload_reads_the_manifest_tells_every_window_and_grants_only_when_confirmed() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "1.0.0", &["https://a.example"]);
    let (catalog, warnings) = Catalog::load(&[dir.path().to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (port, _provider) = start_with(catalog).await;
    let mut c = client(port).await;
    let mut other = client(port).await;

    write(
        dir.path(),
        "1.1.0",
        &["https://a.example", "https://b.example"],
    );
    let reloaded = c.call("plugin.reload", json!({ "plugin": "notes" })).await;
    let result = &reloaded["result"];
    assert_eq!(result["plugin"], "notes", "{reloaded}");
    assert_eq!(result["version"], "1.1.0");
    assert_eq!(result["ungranted"][0]["workspace"], "default");
    let new = result["ungranted"][0]["permissions"].clone();
    assert_eq!(new["network"], json!(["https://b.example"]));
    // Every connection is told, not only the one that asked.
    let told = other.notification("plugin.reloaded").await;
    assert_eq!(told["params"], json!({ "plugin": "notes" }));

    // What was shown is granted; something else is refused.
    let mut wrong = new.clone();
    wrong["network"] = json!(["https://c.example"]);
    let grant = |permissions: &Value| json!({ "workspace": "default", "plugin": "notes", "permissions": permissions });
    let refused = c.call("plugin.grantNew", grant(&wrong)).await;
    assert_eq!(code(&refused), -32002);
    assert_eq!(refused["error"]["data"]["reason"], "changed");
    let granted = c.call("plugin.grantNew", grant(&new)).await;
    assert_eq!(granted["result"], json!({}), "{granted}");
    let again = c.call("plugin.reload", json!({ "plugin": "notes" })).await;
    assert_eq!(again["result"]["ungranted"], json!([]), "{again}");

    // A manifest that no longer reads is refused and the plugin stays as it was.
    std::fs::write(dir.path().join("notes/plugin.json"), "{").unwrap();
    let broken = c.call("plugin.reload", json!({ "plugin": "notes" })).await;
    assert_eq!(code(&broken), -32602);
    let unknown = c.call("plugin.reload", json!({ "plugin": "nope" })).await;
    assert_eq!(code(&unknown), -32001);
}
