//! Over the WebSocket: `plugin.updates` offers each plugin installed from a source the highest
//! version its source offers that fits this Papote (a security fix on the way flags it), never a
//! version that needs a later Papote, never an update to a file install; a version the source
//! withdraws later is flagged `activeYanked` at the next check, which tells every window
//! `plugin.updatesChanged`. The repository is made with `papote-publish`'s own operations.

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
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn manifest(id: &str, version: &str, papote: Option<&str>) -> Value {
    let mut m = json!({ "id": id, "name": id, "version": version, "api": 1 });
    if let Some(range) = papote {
        m["papote"] = json!(range);
    }
    m
}

/// A zip at `path` holding `manifest`.
fn package(path: &Path, manifest: &Value) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    w.start_file("plugin.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    w.write_all(manifest.to_string().as_bytes()).unwrap();
    w.finish().unwrap();
}

/// A repository at `<dir>/repo`, its keys and root. `notes`: 1.0.0, 1.0.1 (a security fix),
/// 1.1.0, and 2.0.0, which needs Papote 99. `later`: 1.0.0 and 1.1.0, which needs Papote 99.
/// `memo`: 1.0.0 and 1.1.0.
async fn repository(dir: &Path) -> (Repo, Keys, Vec<u8>) {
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
    let published = [
        ("notes", "1.0.0", None, false),
        ("notes", "1.0.1", None, true),
        ("notes", "1.1.0", None, false),
        ("notes", "2.0.0", Some(">=99.0.0"), false),
        ("later", "1.0.0", None, false),
        ("later", "1.1.0", Some(">=99.0.0"), false),
        ("memo", "1.0.0", None, false),
        ("memo", "1.1.0", None, false),
    ];
    for (id, version, papote, security) in published {
        let zip = dir.join(format!("{id}-{version}.zip"));
        package(&zip, &manifest(id, version, papote));
        let checks = PluginChecks::default();
        add_plugin(&repo, &keys, &zip, Channel::Stable, &checks, security)
            .await
            .unwrap();
    }
    let root = std::fs::read(repo.root_path()).unwrap();
    (repo, keys, root)
}

/// A server with one folder source, `acme`, over `folder`, trusting `root`.
async fn server(data: &Path, folder: &Path, root: &[u8]) -> common::Server {
    let fingerprint = root_fingerprint(root).unwrap();
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    let sources = json!({ "version": 1, "sources": [
        { "id": "acme", "kind": "offline-export", "name": "Acme copy",
          "address": folder.to_string_lossy(), "rootFingerprint": fingerprint },
    ]});
    std::fs::write(data.join("plugins/sources.json"), sources.to_string()).unwrap();
    let state = data.join("plugin-sources/acme");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("root.json"), root).unwrap();

    let store = Arc::new(InstalledStore::new(data));
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store,
        local: catalog.local_ids(),
        incoming: Arc::new(Incoming::new(data)),
    });
    stores.experimental = common::experimental_on();
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(data)),
        CatalogueConfig::default(),
    ));
    start_stores_bare(stores, catalog).await
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c
}

/// Checks `acme` and waits until its row says it was checked after `after` (ms).
async fn check(c: &mut Client, after: i64) {
    c.call("plugin.sourceCheck", json!({ "id": "acme" })).await;
    for _ in 0..200 {
        let rows = c.call("plugin.sources", json!({})).await;
        let row = &rows["result"]["sources"][0];
        if row["state"] == "ok" && row["lastChecked"].as_i64().is_some_and(|t| t > after) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("acme was never checked");
}

/// Installs `version` of `plugin` from `acme`.
async fn install_from_source(c: &mut Client, plugin: &str, version: &str) {
    let plan = c
        .call(
            "plugin.sourcePlan",
            json!({ "source": "acme", "plugin": plugin, "version": version }),
        )
        .await;
    let id = plan["result"]["planId"].clone();
    let done = c.call("plugin.install", json!({ "planId": id })).await;
    assert_eq!(done["result"]["version"], version, "{plan} {done}");
}

#[tokio::test]
async fn installed_plugins_are_offered_what_their_own_source_offers() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (repo, keys, root) = repository(dir).await;
    let data = dir.join("data");
    let server = server(&data, repo.dir(), &root).await;
    let mut c = client(server.port).await;

    // An unknown field is refused, as by every other method.
    let refused = c.call("plugin.updates", json!({ "force": true })).await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");

    // Until the check at start has ended the news is not all in: not settled (D21).
    let before = c.call("plugin.updates", json!({})).await;
    assert_eq!(
        before["result"],
        json!({ "offers": [], "withdrawn": [], "checkedAt": null, "settled": false }),
        "{before}"
    );
    check(&mut c, 0).await;

    // `memo` from a file: its source's 1.1.0 is never an update of it.
    let zip = dir.join("memo-by-hand.zip");
    package(&zip, &manifest("memo", "1.0.0", None));
    let plan = c
        .call(
            "plugin.installPlan",
            json!({ "path": zip.display().to_string(), "mode": "copy" }),
        )
        .await;
    let id = plan["result"]["planId"].clone();
    c.call("plugin.install", json!({ "planId": id })).await;
    // `later` from the source: its only newer version needs Papote 99.
    install_from_source(&mut c, "later", "1.0.0").await;
    // `notes` from the source: 1.1.0 fits, 2.0.0 does not.
    install_from_source(&mut c, "notes", "1.0.0").await;
    let told = c.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 1 }), "{told}");

    let answer = c.call("plugin.updates", json!({})).await;
    let result = &answer["result"];
    assert_eq!(
        result["offers"],
        json!([{ "plugin": "notes", "installed": "1.0.0", "offered": "1.1.0",
                 "source": "acme", "security": true, "change": "minor",
                 "activeYanked": false, "automatic": false }]),
        "{answer}"
    );
    let checked_at = result["checkedAt"].as_i64().unwrap();

    // The publisher withdraws 1.0.0: the next check flags it and tells every window.
    let mut watcher = client(server.port).await;
    ops::yank(&repo, &keys, "plugins/notes/1.0.0")
        .await
        .unwrap();
    check(&mut c, checked_at).await;
    let told = watcher.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 1 }), "{told}");
    let answer = c.call("plugin.updates", json!({})).await;
    let offers = &answer["result"]["offers"];
    assert_eq!(offers.as_array().map(Vec::len), Some(1), "{answer}");
    assert_eq!(offers[0]["activeYanked"], true, "{answer}");
    assert_eq!(offers[0]["offered"], "1.1.0");

    // Updated to 1.1.0, nothing is left to offer.
    install_from_source(&mut c, "notes", "1.1.0").await;
    let told = watcher.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 0 }), "{told}");

    // Then 1.1.0 is withdrawn with nothing newer that fits: told apart from an offer.
    let checked_at = c.call("plugin.updates", json!({})).await["result"]["checkedAt"]
        .as_i64()
        .unwrap();
    ops::yank(&repo, &keys, "plugins/notes/1.1.0")
        .await
        .unwrap();
    check(&mut c, checked_at).await;
    let told = watcher.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 1 }), "{told}");
    let answer = c.call("plugin.updates", json!({})).await;
    assert_eq!(answer["result"]["offers"], json!([]), "{answer}");
    assert_eq!(
        answer["result"]["withdrawn"],
        json!([{ "plugin": "notes", "version": "1.1.0", "source": "acme" }]),
        "{answer}"
    );

    // `later` 1.0.0 is installed; with both its versions withdrawn the plugin has nothing
    // offered left, and is still reported withdrawn, and is not listed as a card to add.
    let checked_at = answer["result"]["checkedAt"].as_i64().unwrap();
    ops::yank(&repo, &keys, "plugins/later/1.0.0")
        .await
        .unwrap();
    ops::yank(&repo, &keys, "plugins/later/1.1.0")
        .await
        .unwrap();
    check(&mut c, checked_at).await;
    let answer = c.call("plugin.updates", json!({})).await;
    let withdrawn = answer["result"]["withdrawn"].as_array().unwrap();
    assert!(
        withdrawn.contains(&json!({ "plugin": "later", "version": "1.0.0", "source": "acme" })),
        "{answer}"
    );
    let listed = c.call("plugin.remoteList", json!({})).await;
    let ids: Vec<&Value> = listed["result"]["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["id"])
        .collect();
    assert!(!ids.contains(&&json!("later")), "{listed}");
}

#[tokio::test]
async fn the_check_at_start_settles_the_news_for_one_digest() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (repo, _keys, root) = repository(dir).await;
    let server = server(&dir.join("data"), repo.dir(), &root).await;
    let mut c = client(server.port).await;
    let before = c.call("plugin.updates", json!({})).await;
    assert_eq!(before["result"]["settled"], false, "{before}");

    // As the binary does once serving: the start check, then the windows are told it settled,
    // whether or not it found anything new.
    server.app.start_source_checks().await;
    for _ in 0..200 {
        let now = c.call("plugin.updates", json!({})).await;
        if now["result"]["settled"] == true {
            let told = c.notification("plugin.updatesChanged").await;
            assert_eq!(told["params"], json!({ "count": 0 }), "{told}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the check at start never settled");
}

#[tokio::test]
async fn offers_say_whether_the_policy_will_apply_them() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (repo, _keys, root) = repository(dir).await;
    let server = server(&dir.join("data"), repo.dir(), &root).await;
    let mut c = client(server.port).await;
    check(&mut c, 0).await;
    // `memo` 1.0.0 -> 1.1.0 is a minor change with no security fix.
    install_from_source(&mut c, "memo", "1.0.0").await;
    let told = c.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 1 }), "{told}");
    let answer = c.call("plugin.updates", json!({})).await;
    assert_eq!(
        answer["result"]["offers"][0]["automatic"], false,
        "{answer}"
    );

    // Patch and security only does not take a minor change: still offered, still not marked.
    c.call(
        "plugin.updateSettings",
        json!({ "policy": "patch-security" }),
    )
    .await;
    let answer = c.call("plugin.updates", json!({})).await;
    assert_eq!(
        answer["result"]["offers"][0]["automatic"], false,
        "{answer}"
    );
}

#[tokio::test]
async fn turning_updates_off_withdraws_the_offers_and_on_offers_them_again() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (repo, _keys, root) = repository(dir).await;
    let server = server(&dir.join("data"), repo.dir(), &root).await;
    let mut c = client(server.port).await;
    check(&mut c, 0).await;
    install_from_source(&mut c, "notes", "1.0.0").await;
    let told = c.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 1 }), "{told}");

    let set = |on: bool| json!({ "flag": "updates", "enabled": on });
    c.call("experimental.set", set(false)).await;
    let told = c.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 0 }), "{told}");
    let off = c.call("plugin.updates", json!({})).await;
    assert_eq!(off["result"]["offers"], json!([]), "{off}");

    // On again: the sources are checked as at start, and the offer is back.
    c.call("experimental.set", set(true)).await;
    let told = c.notification("plugin.updatesChanged").await;
    assert_eq!(told["params"], json!({ "count": 1 }), "{told}");
    let on = c.call("plugin.updates", json!({})).await;
    assert_eq!(on["result"]["offers"][0]["offered"], "1.1.0", "{on}");
}
