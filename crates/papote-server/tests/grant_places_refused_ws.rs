//! Over the WebSocket: while the installed copy of a plugin is refused (its `papote` range
//! leaves this Papote out), it still holds the plugin's id against a saved local folder's copy,
//! as at start. A folder added, or one refused read again, stays refused for that id, so an
//! install of a fixed version is not refused for a local copy holding the id.

use crate::common;
use crate::grant_places_ws::{client, install, install_on_disk, stores, views, write_plugin};

use common::{Client, start_stores_bare};
use papote_core::plugin::grant_place::GrantedPlaces;
use papote_plugin_host::{Catalog, InstalledStore};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// `dash` 1.0.0 installed in `data` from `<tmp>/package`, then its `plugin.json` changed to ask
/// for a Papote far newer than this one: refused at the next read.
fn installed_too_new(tmp: &Path, data: &Path) -> Arc<InstalledStore> {
    let package = tmp.join("package");
    write_plugin(&package, "dash", "1.0.0", "https://a.example");
    let installed = Arc::new(InstalledStore::new(data));
    install_on_disk(&installed, &package);
    let dir = installed.version_dir("dash", "1.0.0").unwrap();
    let file = dir.join("plugin.json");
    let m = json!({ "id": "dash", "name": "dash", "version": "1.0.0", "api": 1,
        "papote": ">=99.0", "permissions": { "network": ["https://a.example"] } });
    let mut perms = std::fs::metadata(&file).unwrap().permissions();
    #[allow(
        clippy::permissions_set_readonly_false,
        reason = "an installed file, changed by hand"
    )]
    perms.set_readonly(false);
    std::fs::set_permissions(&file, perms).unwrap();
    std::fs::write(&file, m.to_string()).unwrap();
    installed
}

fn folder_source(dir: &Path) -> Value {
    json!({ "kind": "local-folder", "name": "Mine", "address": dir.to_string_lossy() })
}

/// The folder's copy is refused for the id the installed one claims, so an install of a fixed
/// version goes through, and the folder's copy stays refused after it.
async fn the_folders_copy_stays_refused_and_the_fix_installs(c: &mut Client, tmp: &Path) {
    let v = views(c).await;
    assert_eq!(v["dash"], Value::Null, "{v}");
    let error = v["folder:dash"]["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("already used by the installed plugin"),
        "{v}"
    );

    let fixed = tmp.join("fixed");
    write_plugin(&fixed, "dash", "1.1.0", "https://a.example");
    let done = install(c, &fixed).await;
    assert_eq!(done["result"]["version"], "1.1.0", "{done}");
    let v = views(c).await;
    assert_eq!(v["dash"]["origin"]["kind"], "installed", "{v}");
    assert_eq!(v["dash"]["version"], "1.1.0", "{v}");
    assert!(v["folder:dash"]["error"].is_string(), "{v}");
}

#[tokio::test]
async fn a_folder_added_while_the_installed_copy_is_refused_does_not_take_its_id() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let installed = installed_too_new(tmp.path(), &data);
    let mine = tmp.path().join("mine");
    write_plugin(&mine.join("dash"), "dash", "0.1.0", "https://a.example");
    let (catalog, _) = Catalog::load_with(&[], Some(&installed), &mut |_| {});
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_stores_bare(stores(&data, store, installed), catalog).await;
    let mut c = client(server.port).await;
    let v = views(&mut c).await;
    assert!(v["folder:dash@1.0.0"]["error"].is_string(), "{v}");

    let added = c.call("plugin.sourceAdd", folder_source(&mine)).await;
    assert!(added["result"]["id"].is_string(), "{added}");
    the_folders_copy_stays_refused_and_the_fix_installs(&mut c, tmp.path()).await;
}

#[tokio::test]
async fn a_refused_folder_read_again_while_the_installed_copy_is_refused_stays_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let installed = installed_too_new(tmp.path(), &data);
    let mine = tmp.path().join("mine");
    write_plugin(&mine.join("dash"), "dash", "0.1.0", "https://a.example");
    // At start the installed copy claims the id: the saved folder's copy is refused.
    let (catalog, _) = Catalog::load_sources(
        &[],
        std::slice::from_ref(&mine),
        Some(&installed),
        &GrantedPlaces::new(),
        &mut |_| {},
    );
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_stores_bare(stores(&data, store, installed), catalog).await;
    let mut c = client(server.port).await;

    // Saving the folder reads its copy, already there, again; a Reload reads it once more.
    let added = c.call("plugin.sourceAdd", folder_source(&mine)).await;
    let id = added["result"]["id"].clone();
    assert!(id.is_string(), "{added}");
    let reloaded = c.call("plugin.sourceReload", json!({ "id": id })).await;
    assert!(reloaded.get("error").is_none(), "{reloaded}");
    the_folders_copy_stays_refused_and_the_fix_installs(&mut c, tmp.path()).await;
}
