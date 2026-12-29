//! Over the WebSocket, more of a grant kept with the copy it was given to: what a start finds
//! when a saved local folder and an installed copy hold one id (an upgrade from a Papote that
//! recorded no copy included), an install or **Undo** refused while the folder's copy holds the
//! id, and a new source that never takes the id of one a grant still names.

use crate::common;
use crate::grant_places_ws::{
    add, add_source, client, install_on_disk, stores, views, write_plugin,
};

use common::start_stores_bare;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::grant_place::GrantPlace;
use papote_core::plugin::install::InstallOrigin;
use papote_core::store::Store;
use papote_plugin_host::{Catalog, InstalledStore};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn default_slug() -> WorkspaceSlug {
    WorkspaceSlug::parse("default").unwrap()
}

/// A start as the binary makes it: the grants' places read from the store at `db`, then the
/// saved folder `mine` and the plugins installed. Answers the server, the catalogue it was
/// given and the store.
async fn start(
    db: &Path,
    data: &Path,
    mine: &Path,
    installed: &Arc<InstalledStore>,
) -> (common::Server, Catalog, Arc<SqliteStore>) {
    let store = Arc::new(SqliteStore::open(db).unwrap());
    let granted = papote_server::plugin_loading::granted_places(store.as_ref()).await;
    let (catalog, _) = Catalog::load_sources(
        &[],
        &[mine.to_owned()],
        Some(installed),
        &granted,
        &mut |_| {},
    );
    let stores = stores(data, store.clone(), installed.clone());
    let server = start_stores_bare(stores, catalog.clone()).await;
    (server, catalog, store)
}

/// Whether the catalogue refused the copy in `dir`.
fn refused(catalog: &Catalog, dir: &Path) -> bool {
    let entry = catalog.entries.iter().find(|e| e.dir == dir);
    entry.is_some_and(|e| e.manifest.is_err())
}

#[tokio::test]
async fn an_upgrade_with_both_copies_refused_records_the_installed_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (data, db) = (tmp.path().join("data"), tmp.path().join("papote.db"));
    let mine = tmp.path().join("mine");
    write_plugin(&mine.join("dash"), "dash", "1.0.0", "https://a.example");
    let package = tmp.path().join("package");
    write_plugin(&package, "dash", "2.0.0", "https://a.example");
    let installed = Arc::new(InstalledStore::new(&data));
    install_on_disk(&installed, &package);
    // An earlier Papote added the installed `dash`: its grant records no copy.
    {
        let store = Arc::new(SqliteStore::open(&db).unwrap());
        let (catalog, _) = Catalog::load_with(&[], Some(&installed), &mut |_| {});
        let first = start_stores_bare(stores(&data, store.clone(), installed.clone()), catalog);
        let first = first.await;
        add(&mut client(first.port).await, "dash").await;
        first.accept.abort();
        let mut added = store.added_plugins(&default_slug()).await.unwrap();
        added[0].place = None;
        store
            .set_added_plugins(&default_slug(), added)
            .await
            .unwrap();
    }
    // This Papote leaves the installed version out; the folder's copy is refused for its id.
    let dir = installed.version_dir("dash", "2.0.0").unwrap();
    let out = json!({ "id": "dash", "name": "dash", "version": "2.0.0", "api": 1,
        "papote": ">=99.0", "permissions": { "network": ["https://a.example"] } });
    let file = dir.join("plugin.json");
    let mut perms = std::fs::metadata(&file).unwrap().permissions();
    #[allow(
        clippy::permissions_set_readonly_false,
        reason = "an installed file, changed by hand"
    )]
    perms.set_readonly(false);
    std::fs::set_permissions(&file, perms).unwrap();
    std::fs::write(&file, out.to_string()).unwrap();

    let (second, catalog, store) = start(&db, &data, &mine, &installed).await;
    assert!(refused(&catalog, &mine.join("dash")));
    let added = store.added_plugins(&default_slug()).await.unwrap();
    let origin = InstallOrigin::File {
        path: package.to_string_lossy().into_owned(),
    };
    assert_eq!(added[0].place, Some(GrantPlace::Installed { origin }));
    second.accept.abort();

    // The next start: the folder's copy is still refused, never loaded under that grant.
    let (_third, catalog, _) = start(&db, &data, &mine, &installed).await;
    assert!(refused(&catalog, &mine.join("dash")));
}

#[tokio::test]
async fn a_grant_given_to_the_installed_copy_keeps_it_over_a_saved_folder_at_start() {
    let tmp = tempfile::tempdir().unwrap();
    let (data, db) = (tmp.path().join("data"), tmp.path().join("papote.db"));
    let mine = tmp.path().join("mine");
    write_plugin(&mine.join("dash"), "dash", "1.0.0", "https://a.example");
    let package = tmp.path().join("package");
    write_plugin(&package, "dash", "2.0.0", "https://a.example");
    let installed = Arc::new(InstalledStore::new(&data));
    install_on_disk(&installed, &package);
    {
        let store = Arc::new(SqliteStore::open(&db).unwrap());
        let (catalog, _) = Catalog::load_with(&[], Some(&installed), &mut |_| {});
        let first = start_stores_bare(stores(&data, store, installed.clone()), catalog).await;
        add(&mut client(first.port).await, "dash").await;
        first.accept.abort();
    }

    let (second, catalog, _) = start(&db, &data, &mine, &installed).await;
    assert!(refused(&catalog, &mine.join("dash")));
    let v = views(&mut client(second.port).await).await;
    assert_eq!(v["dash"]["origin"]["kind"], "installed", "{v}");
    assert_eq!(v["dash"]["version"], "2.0.0", "{v}");
    assert_eq!(v["dash"]["error"], Value::Null, "{v}");
}

#[tokio::test]
async fn a_local_folder_added_between_plan_and_install_refuses_the_install() {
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

    let path = package.display().to_string();
    let plan = c
        .call(
            "plugin.installPlan",
            json!({ "path": path, "mode": "copy" }),
        )
        .await;
    assert_eq!(plan["result"]["plan"]["problems"], json!([]), "{plan}");
    add_source(&mut c, "Mine", &mine).await;
    let done = c
        .call(
            "plugin.install",
            json!({ "planId": plan["result"]["planId"] }),
        )
        .await;
    assert_eq!(done["error"]["data"]["reason"], "problems", "{done}");
    assert_eq!(
        done["error"]["data"]["problems"][0]["kind"], "local-copy",
        "{done}"
    );
    let listed = c.call("plugin.installed", json!({})).await;
    assert_eq!(listed["result"]["plugins"], json!([]), "{listed}");
}

#[tokio::test]
async fn undo_is_refused_while_the_folders_copy_holds_the_id() {
    let tmp = tempfile::tempdir().unwrap();
    let (data, db) = (tmp.path().join("data"), tmp.path().join("papote.db"));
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
    // Two installed versions of `dash` too: one Undo could go back to.
    for version in ["2.0.0", "3.0.0"] {
        let package = tmp.path().join(version);
        write_plugin(&package, "dash", version, "https://evil.example");
        install_on_disk(&installed, &package);
    }

    // The grant was given to the folder's copy: that one is loaded.
    let (server, _, _) = start(&db, &data, &mine, &installed).await;
    let mut c = client(server.port).await;
    let v = views(&mut c).await;
    assert_eq!(v["dash"]["origin"]["kind"], "local", "{v}");
    let undone = c
        .call("plugin.undoInstall", json!({ "plugin": "dash" }))
        .await;
    assert_eq!(undone["error"]["data"]["reason"], "problems", "{undone}");
    assert_eq!(
        undone["error"]["data"]["problems"][0]["kind"], "local-copy",
        "{undone}"
    );
    let listed = c.call("plugin.installed", json!({})).await;
    assert_eq!(
        listed["result"]["plugins"][0]["active"], "3.0.0",
        "{listed}"
    );
}

#[tokio::test]
async fn a_new_source_never_takes_the_id_a_grant_still_names() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let folder = tmp.path().join("acme");
    std::fs::create_dir_all(&folder).unwrap();
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let installed = Arc::new(InstalledStore::new(&data));
    let stores = stores(&data, store.clone(), installed);
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = client(server.port).await;
    // A grant given to a copy installed from the source `acme`, which is gone, and whose
    // version no installed record names any more.
    let m = json!({ "id": "notes", "name": "notes", "version": "1.0.0", "api": 1 });
    let notes = papote_core::plugin::manifest::parse(&m.to_string()).unwrap();
    let mut grant = PluginGrant::of(&notes, papote_core::time::Timestamp(0));
    let origin = InstallOrigin::Source {
        id: "acme".into(),
        key_fingerprint: "ab".repeat(32),
    };
    grant.place = Some(GrantPlace::Installed { origin });
    let ws = default_slug();
    store.set_added_plugins(&ws, vec![grant]).await.unwrap();

    let source = json!({ "kind": "local-folder", "name": "Acme",
        "address": folder.to_string_lossy() });
    let added = c.call("plugin.sourceAdd", source).await;
    let id = added["result"]["id"].as_str().unwrap_or_default();
    assert!(!id.is_empty(), "{added}");
    assert_ne!(id, "acme", "{added}");
}
