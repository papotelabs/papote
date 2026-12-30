//! Over the WebSocket: the auto-update policy (row 203 step 11). Ask and Never apply nothing;
//! Patch and security only applies a patch or a security fix, and not a minor; All compatible
//! applies the minor too; a plan that adds a permission is never applied by itself. Each update
//! sends `plugin.autoUpdated` and raises a `plugin-updated` bell entry. A plugin added to a
//! workspace where a turn runs waits for the turn to end. The repository is made with
//! `papote-publish`'s own operations, served as a folder source.

use crate::common;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::Ed25519KeyPair;
use common::{Client, start_stores_bare};
use papote_artifacts::client::root_fingerprint;
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::Channel;
use papote_artifacts::repo::{Keys, Repo};
use papote_core::fakes::Script;
use papote_core::plugin::grant_place::{GrantPlace, GrantedPlaces};
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_core::provider::ProviderEvent;
use papote_plugin_host::installed::Incoming;
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// A published version: id, version, security fix, network permission asked.
type Published = (&'static str, &'static str, bool, bool);

fn manifest(id: &str, version: &str, network: bool) -> Value {
    let mut m = json!({ "id": id, "name": id, "version": version, "api": 1 });
    if network {
        m["permissions"] = json!({ "network": ["https://a.example"] });
    }
    m
}

/// A repository at `<dir>/repo` holding `published`; its folder's root.
async fn repository(dir: &Path, published: &[Published]) -> Vec<u8> {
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
    for &(id, version, security, network) in published {
        let zip = dir.join(format!("{id}-{version}.zip"));
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        w.start_file("plugin.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        let m = manifest(id, version, network);
        w.write_all(m.to_string().as_bytes()).unwrap();
        w.finish().unwrap();
        let checks = PluginChecks::default();
        add_plugin(&repo, &keys, &zip, Channel::Stable, &checks, security)
            .await
            .unwrap();
    }
    std::fs::read(repo.root_path()).unwrap()
}

/// A server with one folder source, `acme`, over `<dir>/repo`, trusting `root`.
async fn server(dir: &Path, root: &[u8]) -> common::Server {
    server_with(dir, root, &[], &GrantedPlaces::new()).await
}

/// [`server`], reading at start the saved local folders `saved` too, of which the copies the
/// grants' places `granted` name are loaded over the installed ones.
async fn server_with(
    dir: &Path,
    root: &[u8],
    saved: &[PathBuf],
    granted: &GrantedPlaces,
) -> common::Server {
    let data = dir.join("data");
    let fingerprint = root_fingerprint(root).unwrap();
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    let sources = json!({ "version": 1, "sources": [
        { "id": "acme", "kind": "offline-export", "name": "Acme copy",
          "address": dir.join("repo").to_string_lossy(), "rootFingerprint": fingerprint },
    ]});
    std::fs::write(data.join("plugins/sources.json"), sources.to_string()).unwrap();
    let state = data.join("plugin-sources/acme");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("root.json"), root).unwrap();

    let store = Arc::new(InstalledStore::new(&data));
    let (catalog, _) = Catalog::load_sources(&[], saved, Some(&store), granted, &mut |_| {});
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
    start_stores_bare(stores, catalog).await
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c
}

/// Checks `acme` and waits until its row says it was checked after `after` (ms); returns when.
async fn check(c: &mut Client, after: i64) -> i64 {
    c.call("plugin.sourceCheck", json!({ "id": "acme" })).await;
    for _ in 0..200 {
        let rows = c.call("plugin.sources", json!({})).await;
        let row = &rows["result"]["sources"][0];
        let checked = row["lastChecked"].as_i64().unwrap_or(0);
        if row["state"] == "ok" && checked > after {
            return checked;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("acme was never checked");
}

/// Installs `version` of `plugin` from `acme`, as the person does.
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

async fn set_policy(c: &mut Client, policy: &str) {
    let set = c
        .call("plugin.updateSettings", json!({ "policy": policy }))
        .await;
    assert_eq!(set["result"]["policy"], policy, "{set}");
}

/// The active version of each installed plugin.
async fn active(c: &mut Client) -> BTreeMap<String, String> {
    let listed = c.call("plugin.installed", json!({})).await;
    listed["result"]["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let id = p["id"].as_str().unwrap().to_owned();
            (id, p["active"].as_str().unwrap().to_owned())
        })
        .collect()
}

fn versions(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Waits a moment for a pass that should apply nothing, then says whether any update was told.
async fn told_nothing(c: &mut Client) -> bool {
    tokio::time::sleep(Duration::from_millis(400)).await;
    c.call("plugin.updates", json!({})).await;
    !c.notes.iter().any(|m| m["method"] == "plugin.autoUpdated")
}

#[tokio::test]
async fn the_policy_applies_what_it_allows_and_never_an_added_permission() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let root = repository(
        dir,
        &[
            ("patchy", "1.0.0", false, false),
            ("patchy", "1.0.1", false, false),
            ("minor", "1.0.0", false, false),
            ("minor", "1.1.0", false, false),
            ("secure", "1.0.0", false, false),
            ("secure", "1.1.0", true, false),
            ("perm", "1.0.0", false, false),
            ("perm", "1.0.1", false, true),
        ],
    )
    .await;
    let server = server(dir, &root).await;
    let mut c = client(server.port).await;
    let checked = check(&mut c, 0).await;
    for plugin in ["patchy", "minor", "secure", "perm"] {
        install_from_source(&mut c, plugin, "1.0.0").await;
    }
    let first = versions(&[
        ("minor", "1.0.0"),
        ("patchy", "1.0.0"),
        ("perm", "1.0.0"),
        ("secure", "1.0.0"),
    ]);

    // Ask (the default), then Never: offers listed, nothing applied, even after a check.
    assert!(told_nothing(&mut c).await);
    set_policy(&mut c, "never").await;
    check(&mut c, checked).await;
    assert!(told_nothing(&mut c).await);
    assert_eq!(active(&mut c).await, first);
    let offers = c.call("plugin.updates", json!({})).await;
    let marks: Vec<&Value> = offers["result"]["offers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| &o["automatic"])
        .collect();
    assert_eq!(marks, vec![&json!(false); 4], "{offers}");

    // Patch and security only: the patch and the security fix, not the minor.
    set_policy(&mut c, "patch-security").await;
    let mut told = BTreeMap::new();
    for _ in 0..2 {
        let n = c.notification("plugin.autoUpdated").await;
        told.insert(n["params"]["plugin"].as_str().unwrap().to_owned(), n);
    }
    assert_eq!(
        told["patchy"]["params"],
        json!({ "plugin": "patchy", "name": "patchy", "from": "1.0.0", "to": "1.0.1",
                "source": "acme", "change": "patch", "security": false })
    );
    assert_eq!(
        told["secure"]["params"],
        json!({ "plugin": "secure", "name": "secure", "from": "1.0.0", "to": "1.1.0",
                "source": "acme", "change": "minor", "security": true })
    );
    assert!(told_nothing(&mut c).await);
    let now = versions(&[
        ("minor", "1.0.0"),
        ("patchy", "1.0.1"),
        ("perm", "1.0.0"),
        ("secure", "1.1.0"),
    ]);
    assert_eq!(active(&mut c).await, now);

    // One bell entry each, with what Undo needs.
    let bell = c.call("notifications.list", json!({})).await;
    let entries: Vec<&Value> = bell["result"]["notifications"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "plugin-updated")
        .collect();
    assert_eq!(entries.len(), 2, "{bell}");
    let patchy = entries
        .iter()
        .find(|n| n["pluginUpdated"]["plugin"] == "patchy")
        .unwrap();
    assert_eq!(patchy["title"], "patchy updated to 1.0.1 (patch)");
    assert_eq!(patchy["pluginUpdated"], told["patchy"]["params"]);
    assert!(patchy.get("workspace").is_none(), "{patchy}");

    // All compatible: the minor too; the permission still asks.
    set_policy(&mut c, "all-compatible").await;
    let n = c.notification("plugin.autoUpdated").await;
    assert_eq!(n["params"]["plugin"], "minor", "{n}");
    assert!(told_nothing(&mut c).await);
    let offers = c.call("plugin.updates", json!({})).await;
    assert_eq!(
        offers["result"]["offers"],
        json!([{ "plugin": "perm", "installed": "1.0.0", "offered": "1.0.1",
                 "source": "acme", "security": false, "change": "patch",
                 "activeYanked": false, "automatic": false }]),
        "{offers}"
    );
    assert_eq!(active(&mut c).await["perm"], "1.0.0");

    // Undo puts the version before the automatic update back.
    let undone = c
        .call("plugin.undoInstall", json!({ "plugin": "patchy" }))
        .await;
    assert_eq!(undone["result"]["version"], "1.0.0", "{undone}");
}

#[tokio::test]
async fn an_update_waits_for_the_turns_where_the_plugin_is_added() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let root = repository(
        dir,
        &[
            ("patchy", "1.0.0", false, false),
            ("patchy", "1.0.1", false, false),
        ],
    )
    .await;
    let server = server(dir, &root).await;
    let mut c = client(server.port).await;
    check(&mut c, 0).await;
    install_from_source(&mut c, "patchy", "1.0.0").await;
    let ws = json!({ "workspace": "default", "plugin": "patchy" });
    let plan = c.call("plugin.addPlan", ws.clone()).await;
    let mut add = ws.clone();
    add["plan"] = plan["result"]["plan"].clone();
    let added = c.call("plugin.add", add).await;
    assert!(added.get("error").is_none(), "{plan} {added}");

    // A turn runs in `default`.
    let id = c.create().await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    server
        .provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Hal".into(),
        ))]));
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Go" }),
    )
    .await;
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| op["value"]["text"] == "Hal")
        .await;

    set_policy(&mut c, "patch-security").await;
    assert!(told_nothing(&mut c).await);
    assert_eq!(active(&mut c).await["patchy"], "1.0.0");
    let deferred = server.app.sources.as_ref().unwrap().auto.deferred();
    assert_eq!(deferred.len(), 1, "{deferred:?}");

    // The turn ends: the update goes through.
    c.call("conversation.stop", json!({ "conversation": id }))
        .await;
    let n = c.notification("plugin.autoUpdated").await;
    assert_eq!(n["params"]["to"], "1.0.1", "{n}");
    assert_eq!(active(&mut c).await["patchy"], "1.0.1");
    // From the source its grant was given to: it runs under that grant, nothing held back.
    let sub = c.resub("workspace/default/plugins").await;
    let view = &sub["snapshot"]["plugins"]["patchy"];
    assert_eq!(view["version"], "1.0.1", "{sub}");
    assert!(
        view["error"].is_null() && view["state"] != "failed",
        "{view}"
    );
}

#[tokio::test]
async fn an_update_while_a_local_folders_copy_holds_the_id_is_left_to_the_person() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let published = [
        ("patchy", "1.0.0", false, false),
        ("patchy", "1.0.1", false, false),
    ];
    let root = repository(dir, &published).await;
    {
        let first = server(dir, &root).await;
        let mut c = client(first.port).await;
        check(&mut c, 0).await;
        install_from_source(&mut c, "patchy", "1.0.0").await;
        first.accept.abort();
    }
    // A saved local folder holds `patchy` too, and the grants were given to its copy: that
    // one is loaded at the next start.
    let mine = dir.join("mine");
    std::fs::create_dir_all(mine.join("patchy")).unwrap();
    let local = manifest("patchy", "0.1.0", false).to_string();
    std::fs::write(mine.join("patchy/plugin.json"), local).unwrap();
    let path = mine.join("patchy").to_string_lossy().into_owned();
    let granted = GrantedPlaces::from([("patchy".to_owned(), vec![GrantPlace::Folder { path }])]);
    let server = server_with(dir, &root, &[mine], &granted).await;
    let mut c = client(server.port).await;
    check(&mut c, 0).await;
    let sub = c.resub("workspace/default/plugins").await;
    let view = &sub["snapshot"]["plugins"]["patchy"];
    assert_eq!(view["origin"]["kind"], "local", "{sub}");

    set_policy(&mut c, "patch-security").await;
    left_to_the_person(&mut c, "patchy").await;
    let told = c.notes.iter().any(|m| m["method"] == "plugin.autoUpdated");
    assert!(!told, "{:?}", c.notes);
    assert_eq!(active(&mut c).await["patchy"], "1.0.0");
}

/// Waits until a pass of the policy has left the update of `plugin` to the person: its offer,
/// which the policy takes, is no longer marked automatic once the pass found its plan needs
/// the person.
async fn left_to_the_person(c: &mut Client, plugin: &str) {
    for _ in 0..200 {
        let offers = c.call("plugin.updates", json!({})).await;
        let listed = offers["result"]["offers"].as_array().cloned();
        let offer = listed
            .unwrap_or_default()
            .into_iter()
            .find(|o| o["plugin"] == plugin);
        if offer.is_some_and(|o| o["automatic"] == false) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the update of {plugin} was never left to the person");
}
