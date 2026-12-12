//! Over the WebSocket: `plugin.installed` lists what is installed under the app data folder,
//! and the plugins topic says where each plugin comes from (`origin`), a local plugin shadowing
//! an installed one of its id.

use crate::common;

use common::{Client, start_stores_bare};
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_plan::InstallScope;
use papote_plugin_host::installed::Candidate;
use papote_plugin_host::installed::Incoming;
use papote_plugin_host::{Catalog, InstalledStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_store_sqlite::SqliteStore;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

fn write_plugin(dir: &Path, id: &str, version: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let manifest = json!({ "id": id, "name": id.to_uppercase(), "version": version, "api": 1 });
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
}

/// Installs `id` `version` into `store` from a package unpacked under `tmp`.
fn install(store: &InstalledStore, tmp: &Path, id: &str, version: &str) {
    let dir = tmp.join(format!("unpacked-{id}-{version}"));
    write_plugin(&dir, id, version);
    let candidate = Candidate {
        dir,
        origin: InstallOrigin::File {
            path: format!("C:/Downloads/{id}.zip"),
        },
        package_sha256: Some("00ff".into()),
    };
    let found = Default::default();
    let local = Default::default();
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: "0.1.0",
        papote_range: None,
    };
    let plan = store.plan(&candidate, &scope).unwrap();
    store
        .apply(&candidate, &plan, &scope, papote_core::time::Timestamp(7))
        .unwrap();
}

#[tokio::test]
async fn installed_plugins_are_listed_loaded_and_shadowed_by_local_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Arc::new(InstalledStore::new(&tmp.path().join("data")));
    install(&store, tmp.path(), "notes", "1.0.0");
    install(&store, tmp.path(), "notes", "1.1.0");
    install(&store, tmp.path(), "demo", "2.0.0");
    let local = tmp.path().join("local");
    write_plugin(&local.join("demo"), "demo", "2.1.0-dev");
    let (catalog, warnings) = Catalog::load_with(&[local], Some(&store), &mut |_| {});
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store,
        local: catalog.local_ids(),
        incoming: Arc::new(Incoming::new(&tmp.path().join("data"))),
    });
    let server = start_stores_bare(stores, catalog).await;
    let mut c = Client::connect(server.port).await;
    c.call("hello", json!({ "api": 1 })).await;

    let listed = c.call("plugin.installed", json!({})).await;
    let plugins = &listed["result"]["plugins"];
    assert_eq!(plugins[0]["id"], "demo", "{listed}");
    assert_eq!(plugins[0]["shadowed"], true);
    assert_eq!(plugins[1]["id"], "notes");
    assert_eq!(plugins[1]["shadowed"], false);
    assert_eq!(plugins[1]["active"], "1.1.0");
    assert_eq!(plugins[1]["previous"], "1.0.0");
    assert_eq!(
        plugins[1]["versions"]["1.1.0"],
        json!({ "origin": { "kind": "file", "path": "C:/Downloads/notes.zip" },
                "checksum": "00ff", "installedAt": 7 })
    );

    let sub = c.resub("workspace/default/plugins").await;
    let views = &sub["snapshot"]["plugins"];
    assert_eq!(
        views["notes"]["origin"],
        json!({ "kind": "installed", "origin": { "kind": "file", "path": "C:/Downloads/notes.zip" },
                "installedAt": 7, "previous": "1.0.0" })
    );
    assert_eq!(views["demo"]["version"], "2.1.0-dev");
    assert_eq!(
        views["demo"]["origin"],
        json!({ "kind": "local", "shadows": { "version": "2.0.0",
                "origin": { "kind": "file", "path": "C:/Downloads/demo.zip" } } })
    );

    let refused = c
        .call("plugin.installed", json!({ "workspace": "default" }))
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
}
