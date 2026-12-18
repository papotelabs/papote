//! Over the WebSocket: `fs.watch` and `fs.unwatch` (a plugin's view asking to be told when files of
//! its granted folders change), and `plugin.reveal`'s permission checks. The change arrives as the
//! server notification `plugin.event` `fs.changed` `{ id, paths }`. The plugin is a manifest without
//! a backend granted `${workspace}`; its roots are resolved with a sandbox whose runner is never
//! started (as in fs_ws.rs).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::{Catalog, Sandbox};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn error_code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

/// A server with `watcher`, added to `default` and granted `${workspace}`, the workspace's folder
/// `work` under `tmp`.
async fn server(tmp: &Path) -> (u16, std::path::PathBuf) {
    let dir = tmp.join("plugins/watcher");
    std::fs::create_dir_all(&dir).unwrap();
    let m = json!({ "id": "watcher", "name": "Watcher", "version": "1.0.0", "api": 1,
        "permissions": { "files": { "read": ["${workspace}"] } } });
    std::fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[tmp.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: tmp.join("no-runner"),
        app_data: tmp.join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let port = start_on_in(store, catalog, Some(sandbox)).await.port;
    let work = tmp.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let mut c = Client::connect(port).await;
    c.hello().await;
    let folder = json!({ "workspace": "default", "settings": { "folder": work } });
    assert!(c.call("settings.set", folder).await.get("error").is_none());
    (port, work)
}

fn watch(id: &str, paths: Value) -> Value {
    json!({ "workspace": "default", "plugin": "watcher", "id": id, "paths": paths })
}

#[tokio::test]
async fn a_change_of_a_watched_file_is_told_to_the_plugins_views() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, work) = server(tmp.path()).await;
    std::fs::write(work.join("a.txt"), "one").unwrap();
    let mut c = Client::connect(port).await;
    c.hello().await;
    c.call("sub", json!({ "topic": "workspace/default/plugins" }))
        .await;

    let started = c
        .call("fs.watch", watch("view1", json!(["a.txt", "later/"])))
        .await;
    assert_eq!(started["result"], json!({}), "{started}");
    // The first look is silent: change the file after it.
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::write(work.join("a.txt"), "three").unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), c.notification("plugin.event"))
        .await
        .expect("an fs.changed within 10 s");
    assert_eq!(
        event["params"],
        json!({ "workspace": "default", "plugin": "watcher", "name": "fs.changed",
                "data": { "id": "view1", "paths": ["a.txt"] } })
    );

    // A path that does not exist yet may be watched: its appearing is a change.
    std::fs::create_dir(work.join("later")).unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), c.notification("plugin.event"))
        .await
        .expect("an fs.changed for the new folder");
    assert_eq!(event["params"]["data"]["paths"], json!(["later/"]));

    let stopped = c
        .call(
            "fs.unwatch",
            json!({ "workspace": "default", "plugin": "watcher", "id": "view1" }),
        )
        .await;
    assert_eq!(stopped["result"], json!({}));
}

#[tokio::test]
async fn a_dot_watches_the_first_granted_folder_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, work) = server(tmp.path()).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    c.call("sub", json!({ "topic": "workspace/default/plugins" }))
        .await;
    let started = c.call("fs.watch", watch("root", json!(["."]))).await;
    assert_eq!(started["result"], json!({}), "{started}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::write(work.join("new.txt"), "").unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), c.notification("plugin.event"))
        .await
        .expect("an fs.changed for the folder within 10 s");
    assert_eq!(
        event["params"]["data"],
        json!({ "id": "root", "paths": ["."] })
    );
}

#[tokio::test]
async fn a_watch_is_refused_outside_the_granted_folders_and_for_a_bad_request() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, _work) = server(tmp.path()).await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    let unknown = json!({ "workspace": "default", "plugin": "nope", "id": "v", "paths": ["a"] });
    assert_eq!(error_code(&c.call("fs.watch", unknown).await), -32001);

    let elsewhere = tmp.path().join("outside").join("x");
    let refused = c
        .call("fs.watch", watch("v", json!([elsewhere.to_string_lossy()])))
        .await;
    assert_eq!(error_code(&refused), -32007, "{refused}");
    assert_eq!(refused["error"]["data"]["reason"], "outside-grant");
    for bad in [
        json!(["../x"]),
        json!(["a/../b"]),
        json!([""]),
        json!(["./a"]),
        json!(["a/./b"]),
        json!(["a\u{0}b"]),
    ] {
        let reply = c.call("fs.watch", watch("v", bad.clone())).await;
        assert_eq!(error_code(&reply), -32602, "{bad}: {reply}");
    }
    let too_many: Vec<String> = (0..17).map(|i| format!("f{i}")).collect();
    let reply = c.call("fs.watch", watch("v", json!(too_many))).await;
    assert_eq!(error_code(&reply), -32602);
    for id in ["not an id", ""] {
        let reply = c.call("fs.watch", watch(id, json!(["a"]))).await;
        assert_eq!(error_code(&reply), -32602, "{id:?}");
    }

    // At most eight watches a plugin on one connection; the same id again replaces its paths.
    for i in 0..8 {
        let ok = c
            .call("fs.watch", watch(&format!("w{i}"), json!(["a"])))
            .await;
        assert_eq!(ok["result"], json!({}), "{ok}");
    }
    let ninth = c.call("fs.watch", watch("w9", json!(["a"]))).await;
    assert_eq!(error_code(&ninth), -32602);
    let again = c.call("fs.watch", watch("w0", json!(["b"]))).await;
    assert_eq!(again["result"], json!({}));
}

#[tokio::test]
async fn reveal_needs_the_grant_and_an_added_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, work) = server(tmp.path()).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let here = work.to_string_lossy().into_owned();
    // The plugin does not hold `reveal`: refused before anything is looked at, whatever the path.
    let params = json!({ "workspace": "default", "plugin": "watcher", "path": here });
    let refused = c.call("plugin.reveal", params).await;
    assert_eq!(error_code(&refused), -32002, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("reveal")
    );
    // A plugin that is not added holds nothing.
    let params = json!({ "workspace": "default", "plugin": "nobody", "path": here });
    let unknown = c.call("plugin.reveal", params).await;
    assert_eq!(error_code(&unknown), -32002, "{unknown}");
}

#[tokio::test]
async fn a_watch_ends_once_its_folder_is_revoked() {
    let tmp = tempfile::tempdir().unwrap();
    let (port, work) = server(tmp.path()).await;
    std::fs::write(work.join("a.txt"), "one").unwrap();
    let mut c = Client::connect(port).await;
    c.hello().await;
    let started = c.call("fs.watch", watch("view1", json!(["a.txt"]))).await;
    assert_eq!(started["result"], json!({}), "{started}");
    tokio::time::sleep(Duration::from_millis(300)).await;

    let revoke = json!({ "workspace": "default", "plugin": "watcher",
        "permissions": { "files": { "read": ["${workspace}"] } } });
    let revoked = c.call("plugin.revoke", revoke).await;
    assert!(revoked.get("error").is_none(), "{revoked}");
    // Whoever may no longer read the folder no longer hears of it.
    std::fs::write(work.join("a.txt"), "three").unwrap();
    let event = tokio::time::timeout(Duration::from_secs(3), c.notification("plugin.event")).await;
    assert!(event.is_err(), "told after the revoke: {event:?}");
}
