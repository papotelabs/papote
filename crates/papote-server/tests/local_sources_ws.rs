//! Over the WebSocket: a saved local folder source (build step 14) is read in place and works
//! with `remoteMarketplace` off. Adding it brings its plugins into the catalogue at once (a
//! folder may be one plugin or several), a local plugin hides the installed one of its id,
//! `plugin.sourceReload` reads the folder again, turning it off or removing it takes its plugins
//! out and puts the installed one back, and the command line's folders are listed as derived
//! rows.

use crate::common;

use common::{Client, start_stores_bare};
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_plan::InstallScope;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::installed::{Candidate, Incoming};
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn write_plugin(dir: &Path, id: &str, version: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let manifest = json!({ "id": id, "name": id, "version": version, "api": 1 });
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
}

fn install(store: &InstalledStore, tmp: &Path, id: &str, version: &str) {
    let dir = tmp.join(format!("unpacked-{id}-{version}"));
    write_plugin(&dir, id, version);
    let candidate = Candidate {
        dir,
        origin: InstallOrigin::File {
            path: format!("C:/Downloads/{id}.zip"),
        },
        package_sha256: None,
    };
    let (found, local) = (Default::default(), Default::default());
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

fn folder(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The plugins topic's views now.
async fn views(c: &mut Client) -> Value {
    c.resub("workspace/default/plugins").await["snapshot"]["plugins"].clone()
}

fn row<'a>(rows: &'a Value, id: &str) -> &'a Value {
    rows["result"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no row {id}: {rows}"))
}

#[tokio::test]
async fn a_local_folder_is_read_in_place_reloaded_and_taken_out_with_the_flag_off() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let store = Arc::new(InstalledStore::new(&data));
    install(&store, tmp.path(), "notes", "1.0.0");
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let cli = tmp.path().join("cli");
    write_plugin(&cli.join("gamma"), "gamma", "1.0.0");
    let dev = tmp.path().join("dev");
    write_plugin(&dev.join("alpha"), "alpha", "9.0.0");
    write_plugin(&dev.join("notes"), "notes", "9.0.0");

    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store,
        local: catalog.local_ids(),
        incoming: Arc::new(Incoming::new(&data)),
    });
    let mut sources = PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        CatalogueConfig::default(),
    );
    sources.command_line = vec![cli.clone()];
    stores.sources = Some(sources);
    let server = start_stores_bare(stores, catalog).await;
    let mut c = Client::connect(server.port).await;
    c.call("hello", json!({ "api": 1 })).await;
    let flags = c.call("experimental.get", json!({})).await;
    assert_eq!(flags["result"]["remoteMarketplace"], false, "{flags}");

    // The command line's folder is a derived row, read from the disk.
    let rows = c.call("plugin.sources", json!({})).await;
    let cmd = row(&rows, "command-line");
    assert_eq!(cmd["derived"], true, "{rows}");
    assert_eq!(cmd["kind"], "local-folder");
    assert_eq!(
        (cmd["state"].as_str(), cmd["pluginCount"].as_u64()),
        (Some("ok"), Some(1))
    );
    assert_eq!(cmd["address"], folder(&cli).as_str());

    // Add: its plugins are in the catalogue at once. Its `notes` is refused, and the installed
    // one stays: a saved source never takes an installed plugin's id, whose grants it would
    // inherit in every workspace.
    let added = c
        .call(
            "plugin.sourceAdd",
            json!({ "kind": "local-folder", "name": "Dev", "address": folder(&dev) }),
        )
        .await;
    assert_eq!(added["result"]["state"], "ok", "{added}");
    assert_eq!(added["result"]["pluginCount"], 2);
    let v = views(&mut c).await;
    assert_eq!(v["alpha"]["origin"]["kind"], "local", "{v}");
    assert_eq!(v["notes"]["version"], "1.0.0", "{v}");
    assert_eq!(v["notes"]["origin"]["kind"], "installed");
    let refused = v["folder:notes"]["error"].as_str().unwrap_or_default();
    assert!(refused.contains("installed plugin"), "{v}");

    // Reload: what changed on disk is read again, what is new comes in.
    write_plugin(&dev.join("alpha"), "alpha", "9.1.0");
    write_plugin(&dev.join("beta"), "beta", "1.0.0");
    let reloaded = c.call("plugin.sourceReload", json!({ "id": "dev" })).await;
    let plugins = reloaded["result"]["plugins"].as_array().unwrap();
    let mut seen: Vec<(&str, &str)> = plugins
        .iter()
        .map(|p| {
            (
                p["plugin"].as_str().unwrap(),
                p["version"].as_str().unwrap(),
            )
        })
        .collect();
    seen.sort_unstable();
    assert_eq!(seen, [("alpha", "9.1.0"), ("beta", "1.0.0")], "{reloaded}");
    let refused = reloaded["result"]["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 1, "{reloaded}");
    assert!(
        refused[0].as_str().unwrap().contains("\"notes\""),
        "{reloaded}"
    );
    let v = views(&mut c).await;
    assert_eq!(v["alpha"]["version"], "9.1.0");
    assert_eq!(v["beta"]["origin"]["kind"], "local");
    // A derived row reloads too, and then says when: it is not saved, the server keeps it.
    let before = c.call("plugin.sources", json!({})).await;
    assert_eq!(row(&before, "command-line")["lastChecked"], Value::Null);
    // The `sourcesChanged` awaited below is the Reload's, not one of the add's.
    c.notes.retain(|m| m["method"] != "plugin.sourcesChanged");
    let derived = c
        .call("plugin.sourceReload", json!({ "id": "command-line" }))
        .await;
    assert!(derived.get("error").is_none(), "{derived}");
    c.notification("plugin.sourcesChanged").await;
    let after = c.call("plugin.sources", json!({})).await;
    let checked = &row(&after, "command-line")["lastChecked"];
    assert!(checked.as_u64().is_some_and(|t| t > 0), "{after}");
    // An unknown one is refused.
    let unknown = c.call("plugin.sourceReload", json!({ "id": "nope" })).await;
    assert_eq!(
        unknown["error"]["data"]["reason"], "unknown-source",
        "{unknown}"
    );

    // Off: its plugins leave, the installed `notes` still there; on: they return, and its
    // `notes` is refused again.
    let off = json!({ "id": "dev", "enabled": false });
    c.call("plugin.sourceUpdate", off).await;
    let v = views(&mut c).await;
    assert!(v.get("alpha").is_none_or(Value::is_null), "{v}");
    assert_eq!(v["notes"]["version"], "1.0.0", "{v}");
    assert_eq!(v["notes"]["origin"]["kind"], "installed");
    let on = json!({ "id": "dev", "enabled": true });
    c.call("plugin.sourceUpdate", on).await;
    let v = views(&mut c).await;
    assert_eq!(v["alpha"]["origin"]["kind"], "local", "{v}");
    assert_eq!(v["notes"]["version"], "1.0.0", "{v}");

    // Removed: gone again, nothing of it left to reload.
    let removed = c.call("plugin.sourceRemove", json!({ "id": "dev" })).await;
    assert!(removed.get("error").is_none(), "{removed}");
    let v = views(&mut c).await;
    assert!(v.get("beta").is_none_or(Value::is_null), "{v}");
    assert_eq!(v["notes"]["version"], "1.0.0");
    let gone = c.call("plugin.sourceReload", json!({ "id": "dev" })).await;
    assert_eq!(gone["error"]["data"]["reason"], "unknown-source", "{gone}");
}

#[tokio::test]
async fn a_saved_folder_that_is_gone_says_so_and_one_plugins_own_folder_is_one_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let mine = tmp.path().join("mine");
    write_plugin(&mine, "solo", "1.0.0");
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        CatalogueConfig::default(),
    ));
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = Client::connect(server.port).await;
    c.call("hello", json!({ "api": 1 })).await;

    let added = c
        .call(
            "plugin.sourceAdd",
            json!({ "kind": "local-folder", "name": "Mine", "address": folder(&mine) }),
        )
        .await;
    assert_eq!(added["result"]["pluginCount"], 1, "{added}");
    assert_eq!(views(&mut c).await["solo"]["version"], "1.0.0");

    std::fs::remove_dir_all(&mine).unwrap();
    let rows = c.call("plugin.sources", json!({})).await;
    let mine_row = row(&rows, "mine");
    assert_eq!(mine_row["state"], "unreachable", "{rows}");
    assert_eq!(mine_row["message"], "This folder is not there.");
}
