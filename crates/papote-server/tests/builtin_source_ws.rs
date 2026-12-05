//! The built-in source: the release's plugins as an offline export registered as a saved source
//! (`papote_server::builtin_source`). Registered once and brought up to date when the app moves
//! or the release's root changes; its plugins are listed and installable with
//! `remoteMarketplace` off; nothing is added to any workspace. The export is made with
//! `papote-publish`'s own operations (`remote_list_ws::repository`).

use crate::common;
use crate::remote_list_ws::repository;

use common::{Client, start_stores_bare};
use papote_artifacts::client::root_fingerprint;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::installed::Incoming;
use papote_plugin_host::sources::ROOT_FILE;
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::builtin_source::{BUILT_IN_ID, BUILT_IN_NAME, Registered, register};
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// The sources saved in `data`, as `plugin.sources` would read them.
fn saved(data: &Path) -> Value {
    let text = std::fs::read_to_string(data.join("plugins/sources.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The saved source `built-in`, or null.
fn built_in(data: &Path) -> Value {
    let all = saved(data);
    all["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == BUILT_IN_ID)
        .cloned()
        .unwrap_or(Value::Null)
}

#[tokio::test]
async fn the_source_is_registered_once_and_follows_the_installation() {
    let tmp = tempfile::tempdir().unwrap();
    let (first, first_root) = repository(tmp.path()).await;
    let data = tmp.path().join("data");
    let store = SourcesStore::new(&data);

    assert_eq!(register(&store, &first).unwrap(), Registered::Created);
    let source = built_in(&data);
    assert_eq!(source["kind"], "offline-export");
    assert_eq!(source["name"], BUILT_IN_NAME);
    assert_eq!(source["enabled"], true);
    assert_eq!(
        source["rootFingerprint"],
        root_fingerprint(&first_root).unwrap()
    );
    let kept = data
        .join("plugin-sources")
        .join(BUILT_IN_ID)
        .join(ROOT_FILE);
    assert_eq!(std::fs::read(&kept).unwrap(), first_root);
    let before = std::fs::read(store.path()).unwrap();

    // Again: nothing is written, and there is still one.
    assert_eq!(register(&store, &first).unwrap(), Registered::Unchanged);
    assert_eq!(std::fs::read(store.path()).unwrap(), before);

    // The person turned it off: that stays through a move of the app to another folder.
    store
        .change(|f| f.update(BUILT_IN_ID, change_enabled(false)))
        .unwrap();
    let moved = tmp.path().join("moved");
    copy_dir(&first, &moved);
    assert_eq!(register(&store, &moved).unwrap(), Registered::Updated);
    let source = built_in(&data);
    assert_eq!(source["enabled"], false);
    assert_eq!(source["address"], moved.to_string_lossy().as_ref());
    assert_eq!(saved(&data)["sources"].as_array().unwrap().len(), 2);

    // A release with another key: the new root replaces the old one and its trust state.
    let other = tmp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    let (second, second_root) = repository(&other).await;
    std::fs::write(kept.with_file_name("tuf-state.json"), b"old state").unwrap();
    assert_eq!(register(&store, &second).unwrap(), Registered::Updated);
    assert_eq!(std::fs::read(&kept).unwrap(), second_root);
    assert!(!kept.with_file_name("tuf-state.json").exists());
    assert_eq!(built_in(&data)["enabled"], false);

    // Removed by the person: registered again at the next start.
    store.remove(BUILT_IN_ID).unwrap();
    assert_eq!(built_in(&data), Value::Null);
    assert_eq!(register(&store, &second).unwrap(), Registered::Created);
}

#[tokio::test]
async fn its_plugins_are_listed_and_installable_with_the_marketplace_off_and_nothing_is_added() {
    let tmp = tempfile::tempdir().unwrap();
    let (folder, _root) = repository(tmp.path()).await;
    let data = tmp.path().join("data");
    let sources = Arc::new(SourcesStore::new(&data));
    assert_eq!(register(&sources, &folder).unwrap(), Registered::Created);

    let installed = Arc::new(InstalledStore::new(&data));
    let (catalog, _) = Catalog::load_with(&[], Some(&installed), &mut |_| {});
    // `Stores::sqlite` leaves every experimental flag off, `remoteMarketplace` too.
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store: installed,
        local: catalog.local_ids(),
        incoming: Arc::new(Incoming::new(&data)),
    });
    stores.sources = Some(PluginSources::new(sources, CatalogueConfig::default()));
    let server = start_stores_bare(stores, catalog).await;
    server.app.start_source_checks().await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    // The row: an offline export, named, read from the folder.
    let row = wait_for_row(&mut c).await;
    assert_eq!(row["name"], BUILT_IN_NAME);
    assert_eq!(row["kind"], "offline-export");
    assert_eq!(row["derived"], false);
    assert_eq!(row["pluginCount"], 2, "{row}");

    // Its plugins are in the Marketplace's listing, `notes` installable, `later` not.
    let listed = c.call("plugin.remoteList", json!({})).await;
    let plugins = listed["result"]["plugins"].as_array().unwrap();
    let notes = plugins.iter().find(|p| p["id"] == "notes").unwrap();
    assert_eq!(notes["version"], "1.0.0", "{listed}");
    assert!(plugins.iter().any(|p| p["id"] == "later"), "{listed}");

    // Installed from it, with no download.
    let plan = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": BUILT_IN_ID, "plugin": "notes" }),
        )
        .await;
    assert_eq!(plan["result"]["origin"]["kind"], "source", "{plan}");
    assert_eq!(plan["result"]["origin"]["id"], BUILT_IN_ID);
    let done = c
        .call(
            "plugin.install",
            json!({ "planId": plan["result"]["planId"] }),
        )
        .await;
    assert_eq!(done["result"]["version"], "1.0.0", "{done}");

    // Installing adds nothing to a workspace: the person (or an agent's proposal) does.
    let list = c
        .call("plugin.list", json!({ "workspace": "default" }))
        .await;
    let any_added = list["result"]["plugins"]
        .as_object()
        .unwrap()
        .values()
        .any(|v| !v["added"].is_null());
    assert!(!any_added, "{list}");
}

/// The `built-in` row of `plugin.sources`, once it is `ok`.
async fn wait_for_row(c: &mut Client) -> Value {
    for _ in 0..200 {
        let rows = c.call("plugin.sources", json!({})).await;
        let found = rows["result"]["sources"]
            .as_array()
            .and_then(|all| all.iter().find(|s| s["id"] == BUILT_IN_ID));
        if let Some(row) = found.filter(|r| r["state"] == "ok") {
            return row.clone();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the built-in source never became ok");
}

fn change_enabled(on: bool) -> papote_core::plugin::sources_edit::SourceChange {
    papote_core::plugin::sources_edit::SourceChange {
        enabled: Some(on),
        ..Default::default()
    }
}

/// Copies the folder `from` to `to`, whole.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
