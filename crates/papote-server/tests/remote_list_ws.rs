//! Over the WebSocket: `plugin.remoteList` merges what the healthy sources offer by priority
//! (the first source's version is the card's, the other is "also in"), lists a version that
//! needs a later Papote as incompatible, and drops a source once a check finds it unreachable;
//! `plugin.remoteLogo` fetches a logo, checks it and keeps it. The repository is made with
//! `papote-publish`'s own operations.

use crate::common;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::Ed25519KeyPair;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{Client, start_stores_bare};
use papote_artifacts::client::root_fingerprint;
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::Channel;
use papote_artifacts::repo::{Keys, Repo};
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::{Catalog, SourcesStore};
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const LOGO: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";

/// A zip holding `manifest` and, when it names one, the logo.
fn package(path: &Path, manifest: &Value) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    w.start_file("plugin.json", options).unwrap();
    w.write_all(manifest.to_string().as_bytes()).unwrap();
    if manifest.get("logo").is_some() {
        w.start_file("logo.png", options).unwrap();
        w.write_all(LOGO).unwrap();
    }
    w.finish().unwrap();
}

/// A repository at `<dir>/repo`: `notes` 1.0.0 with a logo, and `later` 1.0.0, which needs
/// Papote 99; its root. Shared with `experimental_ws`.
pub(crate) async fn repository(dir: &Path) -> (PathBuf, Vec<u8>) {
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
    let manifests = [
        json!({ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1,
                "description": "Short notes", "logo": "logo.png" }),
        json!({ "id": "later", "name": "Later", "version": "1.0.0", "api": 1,
                "papote": ">=99.0.0" }),
    ];
    for manifest in manifests {
        let zip = dir.join(format!("{}.zip", manifest["id"].as_str().unwrap()));
        package(&zip, &manifest);
        add_plugin(
            &repo,
            &keys,
            &zip,
            Channel::Stable,
            &PluginChecks::default(),
            false,
        )
        .await
        .unwrap();
    }
    let root = std::fs::read(repo.root_path()).unwrap();
    (repo.dir().to_path_buf(), root)
}

fn export(id: &str, folder: &Path, fingerprint: &str) -> Value {
    json!({ "id": id, "kind": "offline-export", "name": format!("Copy {id}"),
            "address": folder.to_string_lossy(), "rootFingerprint": fingerprint })
}

/// Polls `plugin.remoteList` until `done` holds of it; the plugins by id.
async fn listed_when(
    c: &mut Client,
    done: impl Fn(&serde_json::Map<String, Value>) -> bool,
) -> serde_json::Map<String, Value> {
    for _ in 0..200 {
        let answer = c.call("plugin.remoteList", json!({})).await;
        let plugins: serde_json::Map<String, Value> = answer["result"]["plugins"]
            .as_array()
            .unwrap_or_else(|| panic!("{answer}"))
            .iter()
            .map(|p| (p["id"].as_str().unwrap().to_owned(), p.clone()))
            .collect();
        if done(&plugins) {
            return plugins;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the listing never settled");
}

#[tokio::test]
async fn the_listing_merges_the_healthy_sources_by_priority_and_serves_their_logos() {
    let tmp = tempfile::tempdir().unwrap();
    let (folder, root) = repository(tmp.path()).await;
    let low_folder = tmp.path().join("low-copy");
    copy_dir(&folder, &low_folder);
    let fingerprint = root_fingerprint(&root).unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    let sources = json!({ "version": 1, "sources": [
        export("high", &folder, &fingerprint),
        export("low", &low_folder, &fingerprint),
    ]});
    std::fs::write(data.join("plugins/sources.json"), sources.to_string()).unwrap();
    for id in ["high", "low"] {
        let state = data.join("plugin-sources").join(id);
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("root.json"), &root).unwrap();
    }
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.experimental = common::experimental_on();
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        CatalogueConfig::default(),
    ));
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = Client::connect(server.port).await;
    c.call("hello", json!({ "api": 1 })).await;

    let before = c.call("plugin.remoteList", json!({})).await;
    assert_eq!(
        before["result"]["plugins"],
        json!([]),
        "nothing checked yet"
    );

    c.call("plugin.sourceCheck", json!({})).await;
    let plugins = listed_when(&mut c, |p| {
        p.get("notes")
            .is_some_and(|n| n["offers"].as_array().is_some_and(|o| !o.is_empty()))
    })
    .await;
    let notes = &plugins["notes"];
    assert_eq!(notes["source"], "high", "{notes}");
    assert_eq!(notes["version"], "1.0.0");
    assert_eq!(notes["name"], "Notes");
    assert_eq!(notes["description"], "Short notes");
    assert_eq!(notes["compatible"], true);
    assert_eq!(notes["hasLogo"], true);
    assert_eq!(notes["stale"], false);
    assert_eq!(notes["installed"], Value::Null);
    assert!(notes["published"].is_number(), "{notes}");
    assert_eq!(
        notes["offers"],
        json!([{ "source": "low", "version": "1.0.0", "compatible": true }])
    );
    let later = &plugins["later"];
    assert_eq!(later["compatible"], false, "{later}");
    assert_eq!(later["papote"], ">=99.0.0");

    // The logo: fetched, checked and kept.
    let logo = c
        .call(
            "plugin.remoteLogo",
            json!({ "source": "high", "plugin": "notes", "version": "1.0.0" }),
        )
        .await;
    assert_eq!(logo["result"]["mime"], "image/png", "{logo}");
    let bytes = STANDARD
        .decode(logo["result"]["data"].as_str().unwrap())
        .unwrap();
    assert_eq!(bytes, LOGO);
    let kept = std::fs::read_dir(data.join("plugin-sources/high/logos"))
        .unwrap()
        .count();
    assert_eq!(kept, 1);
    let none = c
        .call(
            "plugin.remoteLogo",
            json!({ "source": "high", "plugin": "later", "version": "1.0.0" }),
        )
        .await;
    assert_eq!(none["result"], Value::Null, "{none}");
    let unknown = c
        .call(
            "plugin.remoteLogo",
            json!({ "source": "nope", "plugin": "notes", "version": "1.0.0" }),
        )
        .await;
    assert_eq!(unknown["error"]["data"]["reason"], "unknown-source");

    // The low copy goes away: once checked, it offers nothing.
    std::fs::remove_dir_all(&low_folder).unwrap();
    c.call("plugin.sourceCheck", json!({ "id": "low" })).await;
    let plugins = listed_when(&mut c, |p| {
        p.get("notes").is_some_and(|n| n["offers"] == json!([]))
    })
    .await;
    assert_eq!(plugins["notes"]["source"], "high");

    // Turned off, the high source lists nothing.
    c.call(
        "plugin.sourceUpdate",
        json!({ "id": "high", "enabled": false }),
    )
    .await;
    let plugins = listed_when(&mut c, |p| p.is_empty()).await;
    assert!(plugins.is_empty());
}

/// Shared with `experimental_ws`.
pub(crate) fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
