//! Over the WebSocket: a plugin's `plugin.json` changed while Papote was closed asks, at the
//! next start, for more than its grant holds. `plugin.ungranted` lists it for a window that
//! connects; `plugin.grantNew` grants it as shown, `plugin.dismissNew` keeps it from being asked
//! again. Nothing is granted by the start.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, Server, start_on};
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn write(dir: &Path, id: &str, version: &str, network: &[&str]) {
    let plugin = dir.join(id);
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = json!({ "id": id, "name": id, "version": version, "api": 1,
        "permissions": { "network": network } });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
}

/// A start over the database `db` that reads the plugins in `found` as they are now.
async fn start(db: &Path, found: &Path) -> Server {
    let (catalog, warnings) = Catalog::load(&[found.to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    start_on(Arc::new(SqliteStore::open(db).unwrap()), catalog).await
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.hello().await;
    c
}

async fn ungranted(c: &mut Client) -> Value {
    let reply = c
        .call("plugin.ungranted", json!({ "workspace": "default" }))
        .await;
    reply["result"]["plugins"].clone()
}

fn entry<'a>(plugins: &'a Value, id: &str) -> &'a Value {
    (plugins.as_array().unwrap().iter())
        .find(|p| p["plugin"] == id)
        .unwrap_or_else(|| panic!("{id} in {plugins}"))
}

#[tokio::test]
async fn a_manifest_changed_between_two_starts_is_asked_for_once_and_granted_only_as_shown() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    let found = dir.path().join("plugins");
    write(&found, "notes", "1.0.0", &["https://a.example"]);
    write(&found, "memo", "1.0.0", &["https://a.example"]);
    let first = start(&db, &found).await;
    let mut c = client(first.port).await;
    assert_eq!(ungranted(&mut c).await, json!([]), "the grants hold all");
    drop(c);
    first.accept.abort();

    // Rebuilt while Papote was closed: each asks for one more host.
    write(
        &found,
        "notes",
        "1.1.0",
        &["https://a.example", "https://b.example"],
    );
    write(
        &found,
        "memo",
        "1.1.0",
        &["https://a.example", "https://c.example"],
    );
    let second = start(&db, &found).await;
    let mut c = client(second.port).await;
    let plugins = ungranted(&mut c).await;
    assert_eq!(plugins.as_array().unwrap().len(), 2, "{plugins}");
    let notes = entry(&plugins, "notes");
    assert_eq!(notes["version"], "1.1.0");
    assert_eq!(notes["heldBack"], json!([]));
    let new = &notes["ungranted"][0];
    assert_eq!(new["workspace"], "default");
    assert_eq!(new["permissions"]["network"], json!(["https://b.example"]));
    assert_eq!(new["requests"][0]["item"], "network:https://b.example");
    let memo_shown = entry(&plugins, "memo")["ungranted"][0]["permissions"].clone();

    // Nothing was granted by the start: notes' grant still holds `a` alone.
    let list = c
        .call("plugin.list", json!({ "workspace": "default" }))
        .await;
    let grant = &list["result"]["plugins"]["notes"]["added"];
    assert_eq!(
        grant["permissions"]["network"],
        json!(["https://a.example"]),
        "{grant}"
    );

    // Granted as shown; dismissed for the other.
    let granted = c
        .call(
            "plugin.grantNew",
            json!({ "workspace": "default", "plugin": "notes", "permissions": new["permissions"] }),
        )
        .await;
    assert_eq!(granted["result"], json!({}), "{granted}");
    let dismissed = c
        .call(
            "plugin.dismissNew",
            json!({ "workspace": "default", "plugin": "memo", "permissions": memo_shown }),
        )
        .await;
    assert_eq!(dismissed["result"], json!({}), "{dismissed}");
    assert_eq!(ungranted(&mut c).await, json!([]));

    let unknown = c
        .call("plugin.ungranted", json!({ "workspace": "nope" }))
        .await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
    drop(c);
    second.accept.abort();

    // The next start does not ask again for what was dismissed.
    let third = start(&db, &found).await;
    let mut c = client(third.port).await;
    assert_eq!(ungranted(&mut c).await, json!([]));
    let all = c.call("plugin.ungranted", json!({})).await;
    assert_eq!(all["result"]["plugins"], json!([]), "{all}");
}
