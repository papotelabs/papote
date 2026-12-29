//! Over the WebSocket: `plugin.sourcePlan` downloads a plugin published with `papote-publish`
//! from a folder source, verified against its root, and `plugin.install` installs it with the
//! origin `source { id, keyFingerprint }`; a file install is replaced only by such a plan, which
//! says so. A package changed after signing is refused, as is a source with a problem (off,
//! unreachable), and an id or version the source does not offer; nothing is left behind.

use crate::common;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::Ed25519KeyPair;
use common::{Client, start_stores_bare};
use papote_artifacts::client::root_fingerprint;
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::Channel;
use papote_artifacts::repo::{Keys, Repo};
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::installed::Incoming;
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn manifest(version: &str) -> Value {
    json!({ "id": "notes", "name": "Notes", "version": version, "api": 1,
            "description": "Short notes", "permissions": { "network": ["https://a.example"] } })
}

/// A zip at `path` holding `manifest`.
pub(crate) fn package(path: &Path, manifest: &Value) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    w.start_file("plugin.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    w.write_all(manifest.to_string().as_bytes()).unwrap();
    w.finish().unwrap();
}

/// An empty repository at `<dir>/repo`, and its signing keys.
pub(crate) async fn new_repository(dir: &Path) -> (Repo, Keys) {
    let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let key = dir.join("key.der");
    std::fs::write(&key, doc.as_ref()).unwrap();
    let repo = Repo::at(&dir.join("repo")).unwrap();
    let all = InitKeys {
        root: key.clone(),
        targets: key.clone(),
        snapshot: key.clone(),
        timestamp: key.clone(),
    };
    ops::init(&repo, &all).await.unwrap();
    let keys = Keys::read(&repo, std::slice::from_ref(&key)).await.unwrap();
    (repo, keys)
}

/// A repository at `<dir>/repo` offering `notes` 1.0.0 and 1.1.0; its folder and root.
pub(crate) async fn repository(dir: &Path) -> (PathBuf, Vec<u8>) {
    let (repo, keys) = new_repository(dir).await;
    for version in ["1.0.0", "1.1.0"] {
        let zip = dir.join(format!("notes-{version}.zip"));
        package(&zip, &manifest(version));
        let checks = PluginChecks::default();
        add_plugin(&repo, &keys, &zip, Channel::Stable, &checks, false)
            .await
            .unwrap();
    }
    let root = std::fs::read(repo.root_path()).unwrap();
    (repo.dir().to_path_buf(), root)
}

pub(crate) struct Setup {
    pub(crate) _tmp: tempfile::TempDir,
    pub(crate) _server: common::Server,
    pub(crate) dir: PathBuf,
    pub(crate) data: PathBuf,
    pub(crate) folder: PathBuf,
    pub(crate) fingerprint: String,
    pub(crate) c: Client,
    pub(crate) other: Client,
}

/// A server with one folder source, `acme`, over a fresh repository, checked once.
async fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let (folder, root) = repository(tmp.path()).await;
    setup_over(tmp, folder, root).await
}

/// A server with one folder source, `acme`, over the repository `folder` (made in `tmp`) whose
/// root is `root`, checked once.
pub(crate) async fn setup_over(tmp: tempfile::TempDir, folder: PathBuf, root: Vec<u8>) -> Setup {
    let dir = tmp.path().to_path_buf();
    let fingerprint = root_fingerprint(&root).unwrap();
    let data = dir.join("data");
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    let sources = json!({ "version": 1, "sources": [
        { "id": "acme", "kind": "offline-export", "name": "Acme copy", "badge": "Acme",
          "address": folder.to_string_lossy(), "rootFingerprint": fingerprint },
    ]});
    std::fs::write(data.join("plugins/sources.json"), sources.to_string()).unwrap();
    let state = data.join("plugin-sources/acme");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("root.json"), &root).unwrap();

    let store = Arc::new(InstalledStore::new(&data));
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store,
        local: Default::default(),
        incoming: Arc::new(Incoming::new(&data)),
    });
    stores.experimental = common::experimental_on();
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        CatalogueConfig::default(),
    ));
    let server = start_stores_bare(stores, catalog).await;
    let mut c = client(server.port).await;
    let other = client(server.port).await;
    check(&mut c, "ok").await;
    Setup {
        _tmp: tmp,
        _server: server,
        dir,
        data,
        folder,
        fingerprint,
        c,
        other,
    }
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c
}

/// Checks `acme` and waits until its row is `state`.
async fn check(c: &mut Client, state: &str) {
    c.call("plugin.sourceCheck", json!({ "id": "acme" })).await;
    for _ in 0..200 {
        let rows = c.call("plugin.sources", json!({})).await;
        if rows["result"]["sources"][0]["state"] == state {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("acme never became {state}");
}

fn reason(reply: &Value) -> &Value {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    &reply["error"]["data"]["reason"]
}

/// Whether no candidate folder is left in `plugin-incoming/`.
fn nothing_incoming(data: &Path) -> bool {
    std::fs::read_dir(data.join("plugin-incoming")).map_or(true, |mut d| d.next().is_none())
}

#[tokio::test]
async fn a_plugin_is_installed_from_a_source_with_its_origin_recorded() {
    let Setup {
        _tmp,
        _server,
        dir,
        data,
        fingerprint,
        mut c,
        mut other,
        ..
    } = setup().await;

    // A file install of 1.0.0 first: a source replaces it only through a plan that says so.
    let zip = dir.join("by-hand.zip");
    package(&zip, &manifest("1.0.0"));
    let path = zip.display().to_string();
    let plan = c
        .call(
            "plugin.installPlan",
            json!({ "path": path, "mode": "copy" }),
        )
        .await;
    let id = plan["result"]["planId"].clone();
    c.call("plugin.install", json!({ "planId": id })).await;
    other.notification("plugin.installedChanged").await;

    // By default the offered version: the highest that fits.
    let shown = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "acme", "plugin": "notes" }),
        )
        .await;
    let r = &shown["result"];
    assert_eq!(r["plan"]["kind"], "update", "{shown}");
    assert_eq!(r["plan"]["version"], "1.1.0");
    assert_eq!(r["details"]["name"], "Notes");
    assert_eq!(
        r["origin"],
        json!({ "kind": "source", "id": "acme", "keyFingerprint": fingerprint })
    );
    assert_eq!(
        r["source"],
        json!({ "id": "acme", "name": "Acme copy", "badge": "Acme",
                "keyFingerprint": fingerprint, "publisher": null, "reviewed": false })
    );
    assert_eq!(r["replacesOrigin"]["kind"], "file", "{shown}");
    assert!(r["planId"].as_str().unwrap().starts_with("i_"));

    let done = c
        .call("plugin.install", json!({ "planId": r["planId"] }))
        .await;
    assert_eq!(done["result"]["version"], "1.1.0", "{done}");
    let told = other.notification("plugin.installedChanged").await;
    assert_eq!(
        told["params"],
        json!({ "plugin": "notes", "change": "installed", "version": "1.1.0" })
    );
    let record: Value =
        serde_json::from_slice(&std::fs::read(data.join("plugins/installed.json")).unwrap())
            .unwrap();
    let text = record.to_string();
    assert!(text.contains(r#""kind":"source""#), "{text}");
    assert!(text.contains(&fingerprint), "{text}");
    assert!(nothing_incoming(&data));

    // Undo goes back to the file install, unchanged.
    let undone = c
        .call("plugin.undoInstall", json!({ "plugin": "notes" }))
        .await;
    assert_eq!(undone["result"]["version"], "1.0.0", "{undone}");

    // A version asked for: offered, or refused.
    let older = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "acme", "plugin": "notes", "version": "1.0.0" }),
        )
        .await;
    assert_eq!(older["result"]["plan"]["kind"], "reinstall", "{older}");
    for (plugin, version) in [("notes", "9.0.0"), ("nope", "1.0.0")] {
        let none = c
            .call(
                "plugin.sourcePlan",
                json!({ "source": "acme", "plugin": plugin, "version": version }),
            )
            .await;
        assert_eq!(reason(&none), "not-offered", "{none}");
    }
    let unknown = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "nope", "plugin": "notes" }),
        )
        .await;
    assert_eq!(reason(&unknown), "unknown-source");
}

#[tokio::test]
async fn a_plan_from_a_source_names_the_local_folder_holding_the_id() {
    let Setup {
        _tmp,
        _server,
        dir,
        mut c,
        ..
    } = setup().await;
    let mine = dir.join("mine");
    std::fs::create_dir_all(mine.join("notes")).unwrap();
    let local = manifest("0.9.0").to_string();
    std::fs::write(mine.join("notes/plugin.json"), local).unwrap();
    let source = json!({ "kind": "local-folder", "name": "Mine",
        "address": mine.to_string_lossy() });
    let added = c.call("plugin.sourceAdd", source).await;
    assert_eq!(added["result"]["state"], "ok", "{added}");

    let shown = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "acme", "plugin": "notes" }),
        )
        .await;
    let problems = &shown["result"]["plan"]["problems"];
    assert_eq!(problems[0]["kind"], "local-copy", "{shown}");
    let folder = mine.join("notes").display().to_string();
    assert_eq!(problems[0]["folder"], folder.as_str(), "{shown}");
}

#[tokio::test]
async fn a_package_changed_after_signing_is_refused_and_nothing_is_kept() {
    let Setup {
        _tmp,
        _server,
        data,
        folder,
        mut c,
        ..
    } = setup().await;
    let target = folder.join("targets/plugins/notes/1.1.0/notes-1.1.0.zip");
    let mut bytes = std::fs::read(&target).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&target, bytes).unwrap();

    let refused = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "acme", "plugin": "notes" }),
        )
        .await;
    assert_eq!(reason(&refused), "source-untrusted", "{refused}");
    assert_eq!(refused["error"]["data"]["source"], "acme");
    for _ in 0..100 {
        if nothing_incoming(&data) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(nothing_incoming(&data));
    let installed = c.call("plugin.installed", json!({})).await;
    assert_eq!(installed["result"]["plugins"], json!([]), "{installed}");
}

#[tokio::test]
async fn a_source_with_a_problem_is_not_installed_from() {
    let Setup {
        _tmp,
        _server,
        folder,
        mut c,
        ..
    } = setup().await;

    // Gone since the last check: the plan's own load finds it, and the row follows.
    let moved = folder.with_extension("moved");
    std::fs::rename(&folder, &moved).unwrap();
    let ask = json!({ "source": "acme", "plugin": "notes" });
    let refused = c.call("plugin.sourcePlan", ask.clone()).await;
    assert_eq!(reason(&refused), "source-unreachable", "{refused}");
    check(&mut c, "unreachable").await;

    // Known unreachable and still gone: refused after a fresh attempt, with the problem now.
    let refused = c.call("plugin.sourcePlan", ask.clone()).await;
    assert_eq!(reason(&refused), "source-unreachable", "{refused}");

    // Back: the plan checks the source itself, the row turns ok, and the install goes on.
    std::fs::rename(&moved, &folder).unwrap();
    let plan = c.call("plugin.sourcePlan", ask.clone()).await;
    assert!(plan["result"]["planId"].is_string(), "{plan}");
    let rows = c.call("plugin.sources", json!({})).await;
    assert_eq!(rows["result"]["sources"][0]["state"], "ok", "{rows}");

    // Off.
    c.call(
        "plugin.sourceUpdate",
        json!({ "id": "acme", "enabled": false }),
    )
    .await;
    let refused = c.call("plugin.sourcePlan", ask).await;
    assert_eq!(reason(&refused), "source-off", "{refused}");
}
