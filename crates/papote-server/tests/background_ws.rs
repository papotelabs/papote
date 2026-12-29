//! Background activities over the WebSocket: the topic `background` and the methods
//! `background.begin`, `background.update` and `background.end`, by which a connection declares
//! its own; what a connection left running ends when it closes; a plugin view's is begun only
//! for a plugin added to its workspace.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, Server, start_bare, start_on};
use papote_core::background::{BackgroundBegin, MAX_PER_PART, PapotePart};
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;

async fn server() -> Server {
    start_bare(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await
}

/// A server whose workspace `default` has the plugin `map` (a manifest with no backend:
/// nothing starts). The folder holds the manifest: keep it for the test.
async fn server_with_map() -> (Server, tempfile::TempDir) {
    let tmp = tempfile::tempdir().unwrap();
    let plugin = tmp.path().join("plugins/map");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = json!({ "id": "map", "name": "Map", "version": "1.0.0", "api": 1 });
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[tmp.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    (start_on(store, catalog).await, tmp)
}

async fn client(server: &Server) -> Client {
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    c
}

/// The one op of the next patch of `background`, whose `seq` must be `seq`.
async fn next_op(watcher: &mut Client, seq: u64) -> Value {
    let patch = watcher.patch().await;
    assert_eq!(patch["topic"], "background");
    assert_eq!(patch["seq"], seq, "{patch}");
    assert_eq!(patch["ops"].as_array().unwrap().len(), 1, "{patch}");
    patch["ops"][0].clone()
}

#[tokio::test]
async fn a_connection_declares_its_own_activities_and_every_window_follows() {
    let server = server().await;
    let mut watcher = client(&server).await;
    let mut declarer = client(&server).await;
    let sub = watcher.resub("background").await;
    assert_eq!(sub["snapshot"], json!({ "slots": [] }));
    let seq = sub["seq"].as_u64().unwrap();

    let begun = declarer
        .call(
            "background.begin",
            json!({ "label": "Downloading the update", "part": "app", "detail": "0.3.0",
                "estimate": { "remainingMs": 60_000 } }),
        )
        .await;
    let id = begun["result"]["id"].as_str().unwrap().to_owned();
    assert!(id.starts_with("bg_"), "{begun}");
    let op = next_op(&mut watcher, seq + 1).await;
    assert_eq!(op["op"], "set");
    assert_eq!(op["path"], json!(["slots", 0]));
    let shown = &op["value"];
    assert_eq!(shown["id"], id.as_str());
    assert_eq!(shown["label"], "Downloading the update");
    assert_eq!(shown["detail"], "0.3.0");
    assert_eq!(shown["source"], json!({ "kind": "papote", "part": "app" }));
    assert_eq!(shown["workspace"], Value::Null);
    let started = shown["startedAt"].as_i64().unwrap();
    assert_eq!(shown["expectedEndAt"], started + 60_000);
    assert!(shown.get("progress").is_none(), "{shown}");

    let updated = declarer
        .call(
            "background.update",
            json!({ "id": id, "progress": 0.5, "estimate": null }),
        )
        .await;
    assert_eq!(updated["result"], json!({}), "{updated}");
    let op = next_op(&mut watcher, seq + 2).await;
    assert_eq!(op["value"]["progress"], 0.5);
    assert_eq!(op["value"]["label"], "Downloading the update");
    assert!(op["value"].get("expectedEndAt").is_none(), "{op}");

    // Another window can neither change nor end it.
    let theirs = watcher
        .call(
            "background.update",
            json!({ "id": id, "label": "Mine now" }),
        )
        .await;
    assert_eq!(theirs["error"]["code"], -32001, "{theirs}");
    let ended = watcher.call("background.end", json!({ "id": id })).await;
    assert_eq!(
        ended["result"],
        json!({}),
        "ending is never an error: {ended}"
    );

    let ended = declarer.call("background.end", json!({ "id": id })).await;
    assert_eq!(ended["result"], json!({}), "{ended}");
    let op = next_op(&mut watcher, seq + 3).await;
    assert_eq!(op["path"], json!(["slots", 0]));
    assert_eq!(op["value"], Value::Null);
    // Ended already: still no error, and nothing more is published.
    let again = declarer.call("background.end", json!({ "id": id })).await;
    assert_eq!(again["result"], json!({}), "{again}");
}

#[tokio::test]
async fn a_closed_connection_takes_its_activities_with_it() {
    let (server, _plugins) = server_with_map().await;
    let mut watcher = client(&server).await;
    let mut declarer = client(&server).await;
    let seq = watcher.resub("background").await["seq"].as_u64().unwrap();
    for label in ["Rendering", "Uploading"] {
        let begun = declarer
            .call(
                "background.begin",
                json!({ "label": label, "plugin": "map", "workspace": "default" }),
            )
            .await;
        assert!(begun["result"]["id"].is_string(), "{begun}");
    }
    let first = next_op(&mut watcher, seq + 1).await;
    assert_eq!(
        first["value"]["source"],
        json!({ "kind": "plugin", "plugin": "map" })
    );
    assert_eq!(first["value"]["workspace"], "default");
    next_op(&mut watcher, seq + 2).await;

    // The window closes with both running: one patch empties both slots.
    drop(declarer);
    let patch = watcher.patch().await;
    assert_eq!(patch["seq"], seq + 3);
    let ops = patch["ops"].as_array().unwrap();
    assert_eq!(ops.len(), 2, "{patch}");
    assert!(ops.iter().all(|op| op["value"].is_null()), "{patch}");
    // A window opened after sees none running.
    let mut late = client(&server).await;
    let sub = late.resub("background").await;
    assert_eq!(sub["snapshot"], json!({ "slots": [null, null] }));
}

#[tokio::test]
async fn a_views_activity_is_begun_only_for_a_plugin_added_to_its_workspace() {
    let (server, _plugins) = server_with_map().await;
    let mut c = client(&server).await;
    let seq = c.resub("background").await["seq"].as_u64().unwrap();
    let created = c.call("workspace.create", json!({ "name": "Other" })).await;
    assert_eq!(created["result"]["workspace"]["slug"], "other", "{created}");
    // An invented plugin, one found but not added there, and a workspace that is not: each
    // refused with -32001 and why, which no other refusal of a begin answers.
    for (plugin, workspace, reason) in [
        ("ghost", "default", "not-added"),
        ("map", "other", "not-added"),
        ("map", "nowhere", "unknown-workspace"),
    ] {
        let refused = c
            .call(
                "background.begin",
                json!({ "label": "Drawing", "plugin": plugin, "workspace": workspace }),
            )
            .await;
        assert_eq!(refused["error"]["code"], -32001, "{refused}");
        assert_eq!(refused["error"]["data"]["reason"], reason, "{refused}");
    }
    // The shell's own work in a workspace names no plugin: not concerned.
    let own = c
        .call(
            "background.begin",
            json!({ "label": "Loading", "workspace": "other" }),
        )
        .await;
    assert!(own["result"]["id"].is_string(), "{own}");
    // Nothing of the refused ones was shown: the next patch is the shell's own, then the
    // view's, of the plugin where it is added.
    let op = next_op(&mut c, seq + 1).await;
    assert_eq!(op["value"]["label"], "Loading");
    let begun = c
        .call(
            "background.begin",
            json!({ "label": "Drawing", "plugin": "map", "workspace": "default" }),
        )
        .await;
    assert!(begun["result"]["id"].is_string(), "{begun}");
    let op = next_op(&mut c, seq + 2).await;
    assert_eq!(
        op["value"]["source"],
        json!({ "kind": "plugin", "plugin": "map" })
    );
}

#[tokio::test]
async fn the_servers_own_work_shows_while_its_guard_lives() {
    let server = server().await;
    let begin =
        BackgroundBegin::papote(PapotePart::Server, "Cloning a repository").with_detail("papote");
    let guard = server.app.background.scope(begin);
    // A window that connects while it runs is given it in the snapshot.
    let mut watcher = client(&server).await;
    let sub = watcher.resub("background").await;
    let slots = sub["snapshot"]["slots"].as_array().unwrap();
    assert_eq!(slots.len(), 1, "{sub}");
    assert_eq!(slots[0]["label"], "Cloning a repository");
    assert_eq!(
        slots[0]["source"],
        json!({ "kind": "papote", "part": "server" })
    );
    drop(guard);
    let op = next_op(&mut watcher, sub["seq"].as_u64().unwrap() + 1).await;
    assert_eq!(op["value"], Value::Null);
}

#[tokio::test]
async fn a_begin_that_cannot_be_shown_is_refused_with_why() {
    let server = server().await;
    let mut c = client(&server).await;
    let code = |reply: &Value| reply["error"]["code"].as_i64();
    let no_label = c.call("background.begin", json!({ "label": " \n" })).await;
    assert_eq!(code(&no_label), Some(-32602), "{no_label}");
    let no_workspace = c
        .call("background.begin", json!({ "label": "x", "plugin": "map" }))
        .await;
    assert_eq!(code(&no_workspace), Some(-32602), "{no_workspace}");
    let as_server = c
        .call(
            "background.begin",
            json!({ "label": "x", "part": "server" }),
        )
        .await;
    assert_eq!(
        code(&as_server),
        Some(-32602),
        "a window is never the server"
    );
    let unknown = c.call("background.pause", json!({})).await;
    assert_eq!(code(&unknown), Some(-32601), "{unknown}");
    // Past the cap of one source: refused, until one of them ends.
    let mut ids = Vec::new();
    for n in 0..MAX_PER_PART {
        let begun = c
            .call("background.begin", json!({ "label": format!("job {n}") }))
            .await;
        ids.push(begun["result"]["id"].as_str().unwrap().to_owned());
    }
    let over = c
        .call("background.begin", json!({ "label": "one more" }))
        .await;
    assert_eq!(code(&over), Some(-32002), "{over}");
    c.call("background.end", json!({ "id": ids[0] })).await;
    let fits = c
        .call("background.begin", json!({ "label": "one more" }))
        .await;
    assert!(fits["result"]["id"].is_string(), "{fits}");
}
