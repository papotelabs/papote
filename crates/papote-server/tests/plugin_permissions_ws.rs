//! Over the WebSocket: `plugin.permissions` and `plugin.changePermissions`, the plugin settings
//! page's "What it may touch": the Granted and Blocked lists with each item's size, and **Remove**,
//! **Block** and **Unblock**, all of a change or none.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, start_with};
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::Path;

fn write(dir: &Path) {
    let plugin = dir.join("notes");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = json!({ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1,
        "permissions": {
            "network": ["https://a.example", "https://b.example"] } });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
}

fn code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

fn items(rows: &Value) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| r["item"].as_str().unwrap().to_owned())
        .collect()
}

fn change(change: Value) -> Value {
    json!({ "workspace": "default", "plugin": "notes", "change": change })
}

#[tokio::test]
async fn the_lists_are_read_and_changed_all_or_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path());
    let (catalog, warnings) = Catalog::load(&[dir.path().to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (port, _provider) = start_with(catalog).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let read = c
        .call(
            "plugin.permissions",
            json!({ "workspace": "default", "plugin": "notes" }),
        )
        .await;
    let granted = &read["result"]["granted"];
    assert_eq!(
        items(granted),
        ["network:https://a.example", "network:https://b.example"],
        "{read}"
    );
    assert_eq!(granted[0]["size"], "small");
    assert_eq!(granted[0]["origin"]["by"], "requested");
    assert!(
        granted[0]["says"].as_str().unwrap().contains("a.example"),
        "{read}"
    );
    assert_eq!(read["result"]["blocked"], json!([]));

    // Block one (it leaves Granted), remove the other.
    let done = c
        .call(
            "plugin.changePermissions",
            change(json!({ "block": ["network:https://a.example"],
                "remove": ["network:https://b.example"] })),
        )
        .await;
    let now = &done["result"]["permissions"];
    assert_eq!(items(&now["granted"]), Vec::<String>::new(), "{done}");
    assert_eq!(items(&now["blocked"]), ["network:https://a.example"]);
    assert_eq!(done["result"]["restarted"], false);

    // Something that is not where it should be changes nothing at all.
    let bad = c
        .call(
            "plugin.changePermissions",
            change(json!({ "unblock": ["network:https://a.example"],
                "remove": ["network:https://nowhere.example"] })),
        )
        .await;
    assert_eq!(code(&bad), -32602, "{bad}");
    let after = c
        .call(
            "plugin.permissions",
            json!({ "workspace": "default", "plugin": "notes" }),
        )
        .await;
    assert_eq!(
        items(&after["result"]["blocked"]),
        ["network:https://a.example"]
    );

    // Unblock puts it back to asking, not granted.
    let lifted = c
        .call(
            "plugin.changePermissions",
            change(json!({ "unblock": ["network:https://a.example"] })),
        )
        .await;
    assert_eq!(lifted["result"]["permissions"]["blocked"], json!([]));
    assert_eq!(lifted["result"]["permissions"]["granted"], json!([]));

    // What the manifest asks and the grant lacks is offered, and granted again by the person's
    // press; what it does not ask is refused, and nothing changes.
    assert_eq!(
        items(&lifted["result"]["permissions"]["available"]),
        ["network:https://a.example", "network:https://b.example"],
        "{lifted}"
    );
    let stranger = c
        .call(
            "plugin.changePermissions",
            change(json!({ "grant": ["network:https://evil.example"] })),
        )
        .await;
    assert_eq!(code(&stranger), -32602, "{stranger}");
    let back = c
        .call(
            "plugin.changePermissions",
            change(json!({ "grant": ["network:https://b.example"] })),
        )
        .await;
    let now = &back["result"]["permissions"];
    assert_eq!(
        items(&now["granted"]),
        ["network:https://b.example"],
        "{back}"
    );
    assert_eq!(items(&now["available"]), ["network:https://a.example"]);
    assert_eq!(now["granted"][0]["origin"]["by"], "person");

    // Naming nothing, a bad item, a plugin not added.
    let nothing = c.call("plugin.changePermissions", change(json!({}))).await;
    assert_eq!(code(&nothing), -32602, "{nothing}");
    let junk = c
        .call(
            "plugin.changePermissions",
            change(json!({ "block": ["junk"] })),
        )
        .await;
    assert_eq!(code(&junk), -32602, "{junk}");
    let ghost = c
        .call(
            "plugin.permissions",
            json!({ "workspace": "default", "plugin": "nope" }),
        )
        .await;
    assert_eq!(code(&ghost), -32001, "{ghost}");
}
