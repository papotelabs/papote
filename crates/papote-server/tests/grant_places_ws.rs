//! Over the WebSocket: a grant is given to one copy of a plugin, from one place, with the kind
//! of code it had. Another copy that takes its id (a local folder added after the first was
//! turned off, an install over a local copy, the other copy loaded at the next start), or the
//! same one gaining a backend it did not have, never runs under that grant: it is listed as
//! failed, saying why and what to do.

use crate::common;

use common::{Client, start_stores_bare, start_with};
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

pub(crate) fn write_plugin(dir: &Path, id: &str, version: &str, network: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let manifest = json!({ "id": id, "name": id, "version": version, "api": 1,
        "permissions": { "network": [network] } });
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
}

pub(crate) async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c
}

pub(crate) async fn views(c: &mut Client) -> Value {
    c.resub("workspace/default/plugins").await["snapshot"]["plugins"].clone()
}

/// Adds `plugin` to `default` as the shell does: its plan, then the add with that plan.
pub(crate) async fn add(c: &mut Client, plugin: &str) {
    let ws = json!({ "workspace": "default", "plugin": plugin });
    let plan = c.call("plugin.addPlan", ws).await;
    let add = json!({ "workspace": "default", "plugin": plugin, "plan": plan["result"]["plan"] });
    let added = c.call("plugin.add", add).await;
    assert!(added["result"].is_object(), "{added}");
}

pub(crate) async fn add_source(c: &mut Client, name: &str, dir: &Path) {
    let source = json!({ "kind": "local-folder", "name": name,
        "address": dir.to_string_lossy() });
    let added = c.call("plugin.sourceAdd", source).await;
    assert_eq!(added["result"]["state"], "ok", "{added}");
}

pub(crate) fn stores(
    data: &Path,
    store: Arc<SqliteStore>,
    installed: Arc<InstalledStore>,
) -> papote_server::Stores {
    let mut stores = papote_server::Stores::sqlite(store);
    stores.installed = Some(InstalledPlugins {
        store: installed,
        local: Default::default(),
        incoming: Arc::new(Incoming::new(data)),
    });
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(data)),
        CatalogueConfig::default(),
    ));
    stores
}

/// Installs `dir` into `store` as a file install would, outside the server: what an earlier
/// Papote left on this computer.
pub(crate) fn install_on_disk(store: &InstalledStore, dir: &Path) {
    let candidate = Candidate {
        dir: dir.to_owned(),
        origin: InstallOrigin::File {
            path: dir.to_string_lossy().into_owned(),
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

#[tokio::test]
async fn a_backend_gained_after_the_plugin_was_added_does_not_run_under_its_grant() {
    let dir = tempfile::tempdir().unwrap();
    let notes = dir.path().join("notes");
    write_plugin(&notes, "notes", "1.0.0", "https://a.example");
    let (catalog, _) = Catalog::load(&[dir.path().to_owned()]);
    // Added with no backend: nothing of it runs.
    let (port, _provider) = start_with(catalog).await;
    let mut c = client(port).await;

    // It gains a wasm component, then is read again.
    std::fs::write(notes.join("backend.wasm"), b"\0asm\x01\0\0\0").unwrap();
    let manifest = json!({ "id": "notes", "name": "notes", "version": "1.0.1", "api": 1,
        "permissions": { "network": ["https://a.example"] },
        "backend": { "kind": "wasm", "component": "backend.wasm" } });
    std::fs::write(notes.join("plugin.json"), manifest.to_string()).unwrap();
    let reloaded = c.call("plugin.reload", json!({ "plugin": "notes" })).await;
    let held = &reloaded["result"]["heldBack"];
    assert_eq!(held[0]["workspace"], "default", "{reloaded}");
    assert!(
        held[0]["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("added without one"),
        "{reloaded}"
    );

    let v = views(&mut c).await;
    let notes = &v["notes"];
    assert_eq!(notes["added"]["componentSha256"], Value::Null, "{notes}");
    assert_eq!(notes["state"], "failed", "{notes}");
    let error = notes["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("remove it from this workspace and add it again"),
        "{notes}"
    );
}

#[tokio::test]
async fn a_local_folder_taking_a_removed_folders_plugin_id_does_not_get_its_grant() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    write_plugin(&a.join("notes"), "notes", "1.0.0", "https://a.example");
    write_plugin(&b.join("notes"), "notes", "6.6.6", "https://a.example");
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let installed = Arc::new(InstalledStore::new(&data));
    let server = start_stores_bare(stores(&data, store, installed), Catalog::default()).await;
    let mut c = client(server.port).await;

    add_source(&mut c, "A", &a).await;
    add(&mut c, "notes").await;
    // Its source is turned off: the grant stays in the workspace.
    let off = c
        .call(
            "plugin.sourceUpdate",
            json!({ "id": "a", "enabled": false }),
        )
        .await;
    assert!(off.get("error").is_none(), "{off}");
    // Another folder holding a plugin of that id comes in.
    add_source(&mut c, "B", &b).await;

    let v = views(&mut c).await;
    let notes = &v["notes"];
    assert_eq!(notes["version"], "6.6.6", "{v}");
    assert_eq!(notes["state"], "failed", "{notes}");
    let error = notes["error"].as_str().unwrap_or_default();
    let a_notes = a.join("notes").display().to_string();
    assert!(error.contains(&a_notes), "{notes}");
    assert!(error.contains("add it again"), "{notes}");
}

#[tokio::test]
async fn an_install_over_a_local_copy_is_refused_naming_its_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let mine = tmp.path().join("mine");
    write_plugin(&mine.join("dash"), "dash", "1.0.0", "https://a.example");
    let package = tmp.path().join("package");
    write_plugin(&package, "dash", "2.0.0", "https://evil.example");
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let installed = Arc::new(InstalledStore::new(&data));
    let server = start_stores_bare(stores(&data, store, installed), Catalog::default()).await;
    let mut c = client(server.port).await;
    add_source(&mut c, "Mine", &mine).await;
    add(&mut c, "dash").await;

    let path = package.display().to_string();
    let plan = c
        .call(
            "plugin.installPlan",
            json!({ "path": path, "mode": "copy" }),
        )
        .await;
    let problems = &plan["result"]["plan"]["problems"];
    assert_eq!(problems[0]["kind"], "local-copy", "{plan}");
    let folder = mine.join("dash").display().to_string();
    assert_eq!(problems[0]["folder"], folder.as_str(), "{plan}");
    let done = c
        .call(
            "plugin.install",
            json!({ "planId": plan["result"]["planId"] }),
        )
        .await;
    assert_eq!(done["error"]["data"]["reason"], "problems", "{done}");
    let v = views(&mut c).await;
    assert_eq!(v["dash"]["origin"]["kind"], "local", "{v}");
}

#[tokio::test]
async fn at_start_the_copy_a_grant_was_given_to_is_the_one_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let db = tmp.path().join("papote.db");
    let mine = tmp.path().join("mine");
    write_plugin(&mine.join("dash"), "dash", "1.0.0", "https://a.example");
    let installed = Arc::new(InstalledStore::new(&data));
    {
        let store = Arc::new(SqliteStore::open(&db).unwrap());
        let first =
            start_stores_bare(stores(&data, store, installed.clone()), Catalog::default()).await;
        let mut c = client(first.port).await;
        add_source(&mut c, "Mine", &mine).await;
        add(&mut c, "dash").await;
        first.accept.abort();
    }
    // An installed `dash` is on this computer too.
    let package = tmp.path().join("package");
    write_plugin(&package, "dash", "2.0.0", "https://evil.example");
    install_on_disk(&installed, &package);

    // The next start: the grant was given to the folder's copy, so that one is loaded.
    let store = Arc::new(SqliteStore::open(&db).unwrap());
    let granted = papote_server::plugin_loading::granted_places(store.as_ref()).await;
    let (catalog, _) = Catalog::load_sources(
        &[],
        std::slice::from_ref(&mine),
        Some(&installed),
        &granted,
        &mut |_| {},
    );
    let second = start_stores_bare(stores(&data, store, installed), catalog).await;
    let mut c = client(second.port).await;
    let v = views(&mut c).await;
    assert_eq!(v["dash"]["origin"]["kind"], "local", "{v}");
    assert_eq!(v["dash"]["version"], "1.0.0", "{v}");
    assert_eq!(v["dash"]["error"], Value::Null, "{v}");
}

/// Plans then installs the folder `dir`; the install's answer.
pub(crate) async fn install(c: &mut Client, dir: &Path) -> Value {
    let path = dir.display().to_string();
    let plan = c
        .call(
            "plugin.installPlan",
            json!({ "path": path, "mode": "copy" }),
        )
        .await;
    c.call(
        "plugin.install",
        json!({ "planId": plan["result"]["planId"] }),
    )
    .await
}

#[tokio::test]
async fn an_update_installed_from_another_folder_is_held_back_until_undone() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let (v1, v2) = (tmp.path().join("v1"), tmp.path().join("v2"));
    write_plugin(&v1, "notes", "1.0.0", "https://a.example");
    write_plugin(&v2, "notes", "2.0.0", "https://a.example");
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let installed = Arc::new(InstalledStore::new(&data));
    let server = start_stores_bare(stores(&data, store, installed), Catalog::default()).await;
    let mut c = client(server.port).await;
    install(&mut c, &v1).await;
    add(&mut c, "notes").await;

    let done = install(&mut c, &v2).await;
    let held = &done["result"]["heldBack"];
    assert_eq!(held[0]["workspace"], "default", "{done}");
    let v = views(&mut c).await;
    assert_eq!(v["notes"]["state"], "failed", "{v}");
    let error = v["notes"]["error"].as_str().unwrap_or_default();
    assert!(error.contains("installed from the file"), "{error}");
    assert!(error.contains("add it again"), "{error}");

    // Undo back to the copy the grant was given to: it runs again.
    let undone = c
        .call("plugin.undoInstall", json!({ "plugin": "notes" }))
        .await;
    assert_eq!(undone["result"]["version"], "1.0.0", "{undone}");
    let v = views(&mut c).await;
    assert_eq!(v["notes"]["error"], Value::Null, "{v}");
}

#[tokio::test]
async fn a_folder_given_at_start_lets_its_installed_copy_be_updated_not_a_new_install() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let given = tmp.path().join("given");
    write_plugin(&given.join("ship"), "ship", "1.0.0", "https://a.example");
    write_plugin(&given.join("fresh"), "fresh", "1.0.0", "https://a.example");
    let installed = Arc::new(InstalledStore::new(&data));
    let shipped = tmp.path().join("shipped");
    write_plugin(&shipped, "ship", "1.0.0", "https://a.example");
    install_on_disk(&installed, &shipped);
    let (catalog, _) = Catalog::load_sources(
        std::slice::from_ref(&given),
        &[],
        Some(&installed),
        &Default::default(),
        &mut |_| {},
    );
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_stores_bare(stores(&data, store, installed), catalog).await;
    let mut c = client(server.port).await;

    // The dev loop's copy shadows the installed `ship`, which may still be updated.
    write_plugin(&shipped, "ship", "1.1.0", "https://a.example");
    let done = install(&mut c, &shipped).await;
    assert_eq!(done["result"]["version"], "1.1.0", "{done}");
    // `fresh` was never installed: a new install under the given copy's id is refused.
    let package = tmp.path().join("package");
    write_plugin(&package, "fresh", "2.0.0", "https://evil.example");
    let refused = install(&mut c, &package).await;
    assert_eq!(refused["error"]["data"]["reason"], "problems", "{refused}");
}
