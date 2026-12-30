//! Over the WebSocket, end to end: a plugin installed from a folder (`plugin.installPlan`, then
//! `plugin.install`), updated with new permissions while it is added, its removal from disk
//! refused while added, **Undo**, then uninstalled; every change in force at once and told to
//! every window.

use crate::common;

use common::{Client, start_stores_bare};
use papote_plugin_host::installed::Incoming;
use papote_plugin_host::{Catalog, InstalledStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The plugin folder `notes` under `dir`, written at `version`, asking for `network`: each
/// version is written into the same folder, so an update comes from the place the first was
/// installed from, and the grants given to that copy carry over.
fn folder(dir: &Path, version: &str, network: &[&str]) -> PathBuf {
    let path = dir.join("notes");
    std::fs::create_dir_all(&path).unwrap();
    let m = json!({ "id": "notes", "name": "Notes", "version": version, "api": 1,
        "description": "Jot things down", "permissions": { "network": network } });
    std::fs::write(path.join("plugin.json"), m.to_string()).unwrap();
    path
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c
}

fn refusal(reply: &Value) -> &Value {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    &reply["error"]["data"]
}

/// Plans then installs the folder at `path`; the install's result.
async fn install(c: &mut Client, path: &Path) -> Value {
    let path = path.display().to_string();
    let plan = c
        .call(
            "plugin.installPlan",
            json!({ "path": path, "mode": "copy" }),
        )
        .await;
    let plan_id = plan["result"]["planId"].clone();
    assert!(plan_id.as_str().unwrap().starts_with("i_"), "{plan}");
    // Counted from the answer, so the shell never reads the server's clock against its own.
    assert_eq!(plan["result"]["expiresInMs"], 600_000, "{plan}");
    let done = c.call("plugin.install", json!({ "planId": plan_id })).await;
    assert!(done["result"].is_object(), "{done}");
    done["result"].clone()
}

#[tokio::test]
async fn a_folder_is_installed_updated_undone_and_uninstalled_without_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let store = Arc::new(InstalledStore::new(&data));
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store,
        local: Default::default(),
        incoming: Arc::new(Incoming::new(&data)),
    });
    let server = start_stores_bare(stores, catalog).await;
    let mut c = client(server.port).await;
    let mut other = client(server.port).await;

    // The plan: the store page, the kind, what it asks for; nothing installed yet.
    let v1 = folder(tmp.path(), "1.0.0", &["https://a.example"]);
    let shown = c
        .call(
            "plugin.installPlan",
            json!({ "path": v1.display().to_string(), "mode": "copy" }),
        )
        .await;
    let r = &shown["result"];
    assert_eq!(r["plan"]["kind"], "new", "{shown}");
    assert_eq!(
        r["plan"]["permissions"]["added"]["network"],
        json!(["https://a.example"])
    );
    assert_eq!(r["plan"]["problems"], json!([]));
    assert_eq!(r["details"]["name"], "Notes");
    assert_eq!(r["details"]["description"], "Jot things down");
    assert_eq!(r["origin"]["kind"], "file");
    assert_eq!(r["logo"], Value::Null);
    let listed = c.call("plugin.installed", json!({})).await;
    assert_eq!(listed["result"]["plugins"], json!([]));

    // Installed: in force at once, every window told, the source folder untouched.
    let plan_id = r["planId"].clone();
    let done = c.call("plugin.install", json!({ "planId": plan_id })).await;
    assert_eq!(done["result"]["version"], "1.0.0", "{done}");
    assert_eq!(done["result"]["kind"], "new");
    let told = other.notification("plugin.installedChanged").await;
    assert_eq!(
        told["params"],
        json!({ "plugin": "notes", "change": "installed", "version": "1.0.0" })
    );
    assert!(v1.join("plugin.json").is_file());
    let sub = c.resub("workspace/default/plugins").await;
    assert_eq!(
        sub["snapshot"]["plugins"]["notes"]["origin"]["kind"],
        "installed"
    );
    // A plan is used once.
    let again = c.call("plugin.install", json!({ "planId": plan_id })).await;
    assert_eq!(refusal(&again)["reason"], "plan-expired");

    // Added to the workspace as any plugin, then updated: the new permission is asked for.
    let plan = c
        .call(
            "plugin.addPlan",
            json!({ "workspace": "default", "plugin": "notes" }),
        )
        .await;
    let add = json!({ "workspace": "default", "plugin": "notes", "plan": plan["result"]["plan"] });
    let added = c.call("plugin.add", add).await;
    assert!(added["result"].is_object(), "{added}");
    let v2 = folder(
        tmp.path(),
        "2.0.0",
        &["https://a.example", "https://b.example"],
    );
    let updated = install(&mut c, &v2).await;
    assert_eq!(updated["kind"], "update");
    assert_eq!(updated["ungranted"][0]["workspace"], "default");
    assert_eq!(
        updated["ungranted"][0]["permissions"]["network"],
        json!(["https://b.example"])
    );
    let reloaded = other.notification("plugin.reloaded").await;
    assert_eq!(reloaded["params"], json!({ "plugin": "notes" }));
    let sub = c.resub("workspace/default/plugins").await;
    assert_eq!(sub["snapshot"]["plugins"]["notes"]["version"], "2.0.0");

    // Removal from disk is refused while it is added; Undo goes back to 1.0.0 at once.
    let refused = c
        .call("plugin.uninstall", json!({ "plugin": "notes" }))
        .await;
    let data = refusal(&refused);
    assert_eq!(data["reason"], "in-use");
    assert_eq!(data["workspaces"], json!(["default"]));
    let undone = c
        .call("plugin.undoInstall", json!({ "plugin": "notes" }))
        .await;
    assert_eq!(undone["result"]["version"], "1.0.0", "{undone}");
    assert_eq!(undone["result"]["kind"], Value::Null);
    let sub = c.resub("workspace/default/plugins").await;
    let view = &sub["snapshot"]["plugins"]["notes"];
    assert_eq!(view["version"], "1.0.0");
    // Updated and undone from the place it was installed from: never held back.
    assert!(
        view["error"].is_null() && view["state"] != "failed",
        "{view}"
    );
    assert_eq!(updated["heldBack"], json!([]), "{updated}");

    // Removed from the workspace, then from disk.
    let removed = c
        .call(
            "plugin.remove",
            json!({ "workspace": "default", "plugin": "notes" }),
        )
        .await;
    assert!(removed["result"].is_object(), "{removed}");
    let gone = c
        .call("plugin.uninstall", json!({ "plugin": "notes" }))
        .await;
    assert_eq!(gone["result"], json!({ "warnings": [] }), "{gone}");
    let sub = c.resub("workspace/default/plugins").await;
    // A key leaving the snapshot is set to `null`, as for any plugin no longer found.
    assert!(sub["snapshot"]["plugins"]["notes"].is_null(), "{sub}");
    let listed = c.call("plugin.installed", json!({})).await;
    assert_eq!(listed["result"]["plugins"], json!([]));
}

#[tokio::test]
async fn a_package_that_cannot_be_read_is_refused_with_its_reason() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let store = Arc::new(InstalledStore::new(&data));
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store,
        local: Default::default(),
        incoming: Arc::new(Incoming::new(&data)),
    });
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = client(server.port).await;

    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let path = empty.display().to_string();
    let none = c
        .call(
            "plugin.installPlan",
            json!({ "path": path, "mode": "copy" }),
        )
        .await;
    assert_eq!(refusal(&none), &json!({ "reason": "no-manifest" }));
    let develop = c
        .call(
            "plugin.installPlan",
            json!({ "path": path, "mode": "develop" }),
        )
        .await;
    assert_eq!(
        refusal(&develop),
        &json!({ "reason": "not-built", "mode": "develop" })
    );
    let undo = c
        .call("plugin.undoInstall", json!({ "plugin": "notes" }))
        .await;
    assert_eq!(refusal(&undo)["reason"], "not-installed");
}

#[tokio::test]
async fn an_uninstall_waits_for_the_install_under_way_to_be_in_force() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let store = Arc::new(InstalledStore::new(&data));
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store,
        local: Default::default(),
        incoming: Arc::new(Incoming::new(&data)),
    });
    let server = start_stores_bare(stores, catalog).await;
    let mut c = client(server.port).await;
    install(&mut c, &folder(tmp.path(), "1.0.0", &[])).await;

    // An install (or an auto-update) between its write and its putting in force.
    let change = server.app.installs.one_change().await;
    let id = c
        .send("plugin.uninstall", json!({ "plugin": "notes" }))
        .await;
    let early = tokio::time::timeout(std::time::Duration::from_millis(300), c.reply(id)).await;
    assert!(early.is_err(), "answered during an install: {early:?}");
    drop(change);
    let done = c.reply(id).await;
    assert!(done["result"].is_object(), "{done}");
}

#[tokio::test]
async fn a_relative_path_is_refused_before_it_is_read() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store: Arc::new(InstalledStore::new(&data)),
        local: Default::default(),
        incoming: Arc::new(Incoming::new(&data)),
    });
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = client(server.port).await;
    for path in ["notes", "./notes", "plugins/notes.zip"] {
        let reply = c
            .call(
                "plugin.installPlan",
                json!({ "path": path, "mode": "copy" }),
            )
            .await;
        assert_eq!(reply["error"]["code"], -32602, "{path}: {reply}");
    }
}
