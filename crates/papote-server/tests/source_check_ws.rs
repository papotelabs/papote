//! Over the WebSocket: `plugin.sourceCheck` reads each enabled source in the background, and
//! `plugin.sources` then shows what it found: an offline export read from its folder (`ok`, its
//! plugin count, fingerprint and the date its copy was made), a folder that is gone and an
//! address nothing answers (`unreachable`, since when), a root that is not the one confirmed
//! (`untrusted`, why), and the catalogue's badge on a copy of it. The repository is made with
//! `papote-publish`'s own operations.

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
use papote_plugin_host::{Catalog, SourcesStore};
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// A repository at `<dir>/repo` holding plugin `notes` 1.0.0 on stable; its root.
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
    let package = dir.join("notes.zip");
    let manifest = json!({ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1 });
    let mut w = zip::ZipWriter::new(std::fs::File::create(&package).unwrap());
    w.start_file("plugin.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    w.write_all(manifest.to_string().as_bytes()).unwrap();
    w.finish().unwrap();
    let checks = PluginChecks::default();
    add_plugin(&repo, &keys, &package, Channel::Stable, &checks, false)
        .await
        .unwrap();
    let root = std::fs::read(repo.root_path()).unwrap();
    (repo.dir().to_path_buf(), root)
}

fn export(id: &str, folder: &Path, fingerprint: &str) -> Value {
    json!({ "id": id, "kind": "offline-export", "name": format!("Copy {id}"),
            "address": folder.to_string_lossy(), "rootFingerprint": fingerprint })
}

/// Polls `plugin.sources` until no row is `checking`; the rows by id.
async fn settled(c: &mut Client) -> serde_json::Map<String, Value> {
    for _ in 0..200 {
        let listed = c.call("plugin.sources", json!({})).await;
        let rows = listed["result"]["sources"].as_array().unwrap().clone();
        if rows.iter().all(|r| r["state"] != "checking") {
            return rows
                .into_iter()
                .map(|r| (r["id"].as_str().unwrap().to_owned(), r))
                .collect();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the sources were never checked");
}

#[tokio::test]
async fn a_check_records_each_sources_state_and_the_rows_show_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (folder, root) = repository(tmp.path()).await;
    let fingerprint = root_fingerprint(&root).unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    // A port that was free a moment ago: nothing listens on it.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let sources = json!({ "version": 1, "sources": [
        export("good", &folder, &fingerprint),
        export("gone", &tmp.path().join("nowhere"), &fingerprint),
        export("wrong", &folder, "0000 1111"),
        { "id": "far", "kind": "company-copy", "name": "Far away",
          "address": format!("https://127.0.0.1:{port}/repo"), "rootFingerprint": fingerprint },
    ]});
    std::fs::write(data.join("plugins/sources.json"), sources.to_string()).unwrap();
    for id in ["good", "gone", "wrong", "far"] {
        let state = data.join("plugin-sources").join(id);
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("root.json"), &root).unwrap();
    }

    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.experimental = common::experimental_on();
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        // This build's catalogue is the repository, at an address nothing answers.
        CatalogueConfig {
            addresses: vec![format!("https://127.0.0.1:{port}")],
            root: Some(root.clone()),
        },
    ));
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = Client::connect(server.port).await;
    c.call("hello", json!({ "api": 1 })).await;

    let before = c.call("plugin.sources", json!({})).await;
    assert_eq!(before["result"]["sources"][0]["state"], "checking");

    let refused = c.call("plugin.sourceCheck", json!({ "id": "nope" })).await;
    assert_eq!(refused["error"]["data"]["reason"], "unknown-source");
    let started = c.call("plugin.sourceCheck", json!({})).await;
    assert_eq!(started["result"], json!({}), "{started}");
    c.notification("plugin.sourcesChanged").await;
    let rows = settled(&mut c).await;

    let good = &rows["good"];
    assert_eq!(good["state"], "ok", "{good}");
    assert_eq!(good["pluginCount"], 1);
    assert_eq!(good["rootFingerprint"], fingerprint.as_str());
    assert_eq!(
        good["badge"], "Papote",
        "a copy of the catalogue: the badge follows the root"
    );
    assert_eq!(rows["wrong"]["badge"], Value::Null);
    assert!(good["since"].is_number(), "made on: {good}");
    assert!(good["lastChecked"].is_number());
    assert!(data.join("plugin-sources/good/index.json").is_file());

    for id in ["gone", "far"] {
        let row = &rows[id];
        assert_eq!(row["state"], "unreachable", "{row}");
        assert!(row["since"].is_number(), "{row}");
        assert!(row["message"].is_string(), "{row}");
        assert_eq!(row["pluginCount"], Value::Null);
    }
    let wrong = &rows["wrong"];
    assert_eq!(wrong["state"], "untrusted", "{wrong}");
    assert!(
        wrong["message"]
            .as_str()
            .unwrap()
            .contains("not the one confirmed"),
        "{wrong}"
    );
    let catalogue = &rows["papote"];
    assert_eq!(catalogue["state"], "unreachable", "{catalogue}");
    assert_eq!(catalogue["rootFingerprint"], fingerprint.as_str());

    // On disk: what was found, for the next start.
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("plugins/sources.json")).unwrap())
            .unwrap();
    let saved: Vec<&Value> = saved["sources"].as_array().unwrap().iter().collect();
    assert_eq!(saved[0]["problem"], Value::Null);
    assert_eq!(saved[1]["problem"], "unreachable");
    assert_eq!(saved[2]["problem"], "untrusted");

    // The folder comes back: the next check clears the problem and its date.
    std::fs::rename(tmp.path().join("repo"), tmp.path().join("nowhere")).unwrap();
    c.call("plugin.sourceCheck", json!({ "id": "gone" })).await;
    for _ in 0..200 {
        let rows = settled(&mut c).await;
        if rows["gone"]["state"] == "ok" {
            assert_eq!(rows["gone"]["pluginCount"], 1);
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the folder was never read again");
}
