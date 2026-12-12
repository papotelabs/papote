//! A hostile source repository, over the WebSocket: an offer of an older version (a
//! downgrade), signatures broken after the last check, a package over the size cap, and
//! versions and logos asked for by names that are paths. The plan says a downgrade is one and
//! the policy never takes it; a broken signature refuses the plan and turns the row
//! `untrusted`; a package over the cap is refused unread; nothing is left in
//! `plugin-incoming/`. The repository (`notes` 1.0.0 and 1.1.0) is
//! [`crate::source_install_ws::repository`].

use crate::common;
use crate::source_install_ws::repository;

use common::{Client, start_stores_bare};
use papote_artifacts::client::root_fingerprint;
use papote_core::plugin::sources_view::CatalogueConfig;
use papote_plugin_host::installed::{Incoming, Limits};
use papote_plugin_host::{Catalog, InstalledStore, SourcesStore};
use papote_server::installed_methods::InstalledPlugins;
use papote_server::sources_methods::PluginSources;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

struct Setup {
    _tmp: tempfile::TempDir,
    _server: common::Server,
    data: PathBuf,
    folder: PathBuf,
    c: Client,
}

/// A server with the folder source `acme` over a fresh repository, its packages read under
/// `limits`, checked once.
async fn setup(limits: Limits) -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let (folder, root) = repository(tmp.path()).await;
    let data = tmp.path().join("data");
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    let sources = json!({ "version": 1, "sources": [
        { "id": "acme", "kind": "offline-export", "name": "Acme copy",
          "address": folder.to_string_lossy(), "rootFingerprint": root_fingerprint(&root).unwrap() },
    ]});
    std::fs::write(data.join("plugins/sources.json"), sources.to_string()).unwrap();
    let state = data.join("plugin-sources/acme");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("root.json"), &root).unwrap();
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.installed = Some(InstalledPlugins {
        store: Arc::new(InstalledStore::new(&data)),
        local: Default::default(),
        incoming: Arc::new(Incoming::with_limits(&data, limits)),
    });
    stores.experimental = common::experimental_on();
    stores.sources = Some(PluginSources::new(
        Arc::new(SourcesStore::new(&data)),
        CatalogueConfig::default(),
    ));
    let server = start_stores_bare(stores, Catalog::default()).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let mut s = Setup {
        _tmp: tmp,
        _server: server,
        data,
        folder,
        c,
    };
    settle(&mut s.c, "ok").await;
    s
}

/// Checks `acme` and waits until its row is `state`; the row.
async fn settle(c: &mut Client, state: &str) -> Value {
    c.call("plugin.sourceCheck", json!({ "id": "acme" })).await;
    row_becomes(c, state).await
}

/// Waits, without asking for a check, until `acme`'s row is `state`; the row.
async fn row_becomes(c: &mut Client, state: &str) -> Value {
    for _ in 0..200 {
        let rows = c.call("plugin.sources", json!({})).await;
        let row = rows["result"]["sources"][0].clone();
        if row["state"] == state {
            return row;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("acme never became {state}");
}

fn reason(reply: &Value) -> &Value {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    &reply["error"]["data"]["reason"]
}

async fn nothing_incoming(data: &Path) -> bool {
    for _ in 0..100 {
        let empty = std::fs::read_dir(data.join("plugin-incoming"))
            .map_or(true, |mut d| d.next().is_none());
        if empty {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

async fn plan(c: &mut Client, version: Option<&str>) -> Value {
    let mut ask = json!({ "source": "acme", "plugin": "notes" });
    if let Some(v) = version {
        ask["version"] = json!(v);
    }
    c.call("plugin.sourcePlan", ask).await
}

#[tokio::test]
async fn a_downgrade_is_planned_as_one_and_never_offered_or_applied() {
    let Setup {
        _tmp,
        _server,
        data,
        mut c,
        ..
    } = setup(Limits::default()).await;
    let newest = plan(&mut c, None).await;
    let done = c
        .call(
            "plugin.install",
            json!({ "planId": newest["result"]["planId"] }),
        )
        .await;
    assert_eq!(done["result"]["version"], "1.1.0", "{done}");

    // The older version: only on request, and named a downgrade.
    let older = plan(&mut c, Some("1.0.0")).await;
    assert_eq!(older["result"]["plan"]["kind"], "downgrade", "{older}");
    assert_eq!(older["result"]["plan"]["replaces"], "1.1.0", "{older}");

    // Not offered as an update, and the most permissive policy does not take it.
    let policy = json!({ "policy": "all-compatible" });
    let set = c.call("plugin.updateSettings", policy).await;
    assert!(set["result"].is_object(), "{set}");
    settle(&mut c, "ok").await;
    let updates = c.call("plugin.updates", json!({})).await;
    assert_eq!(updates["result"]["offers"], json!([]), "{updates}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let installed = c.call("plugin.installed", json!({})).await;
    let text = installed.to_string();
    assert!(text.contains("1.1.0"), "{text}");

    // Versions named by paths or garbage: not offered.
    let long = "1.".repeat(5_000) + "0";
    for version in [
        "../1.0.0",
        "1.0.0/../1.1.0",
        "",
        "v1.1.0",
        " 1.1.0",
        "*",
        long.as_str(),
    ] {
        let r = plan(&mut c, Some(version)).await;
        let code = r["error"]["code"].as_i64();
        assert!(matches!(code, Some(-32002 | -32602)), "{version:?}: {r}");
        if code == Some(-32002) {
            assert_eq!(reason(&r), "not-offered", "{version:?}: {r}");
        }
    }
    // A plugin named by a path: not offered, never read from the disk.
    for plugin in ["../notes", "notes/../notes", "NOTES", ""] {
        let r = c
            .call(
                "plugin.sourcePlan",
                json!({ "source": "acme", "plugin": plugin }),
            )
            .await;
        assert_eq!(r["error"]["code"], -32002, "{plugin:?}: {r}");
    }
    // A logo asked for by such names: none.
    for (plugin, version) in [
        ("../notes", "1.0.0"),
        ("notes", "../../1.1.0"),
        ("notes", "9.9.9"),
    ] {
        let logo = json!({ "source": "acme", "plugin": plugin, "version": version });
        let r = c.call("plugin.remoteLogo", logo).await;
        assert_eq!(r["result"], Value::Null, "{plugin} {version}: {r}");
    }
    // The downgrade's plan is kept for plugin.install: its candidate, and nothing else.
    let kept = std::fs::read_dir(data.join("plugin-incoming"))
        .unwrap()
        .count();
    assert_eq!(kept, 1);
}

/// Breaks the first signature of each metadata file whose name contains `role`.
fn break_signatures(folder: &Path, role: &str) {
    let mut broken = 0;
    for entry in std::fs::read_dir(folder.join("metadata")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.contains(role) || name.contains("root") {
            continue;
        }
        let mut doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let sig = doc["signatures"][0]["sig"].as_str().unwrap().to_owned();
        let flipped = match sig.chars().next() {
            Some('0') => format!("1{}", &sig[1..]),
            _ => format!("0{}", &sig[1..]),
        };
        doc["signatures"][0]["sig"] = json!(flipped);
        std::fs::write(&path, doc.to_string()).unwrap();
        broken += 1;
    }
    assert!(broken > 0, "no {role} metadata in {}", folder.display());
}

#[tokio::test]
async fn signatures_broken_since_the_check_refuse_the_plan_and_the_row_says_so() {
    let Setup {
        _tmp,
        _server,
        data,
        folder,
        mut c,
    } = setup(Limits::default()).await;
    let listed = c.call("plugin.remoteList", json!({})).await;
    assert_eq!(listed["result"]["plugins"][0]["id"], "notes", "{listed}");

    break_signatures(&folder, "timestamp");
    let refused = plan(&mut c, None).await;
    let why = reason(&refused).as_str().unwrap().to_owned();
    assert!(
        ["source-untrusted", "source-unreachable"].contains(&why.as_str()),
        "{refused}"
    );
    let row = settle(&mut c, "untrusted").await;
    assert!(row["message"].is_string(), "{row}");

    // Unhealthy: lists only what was installed from it (nothing), offers nothing.
    let listed = c.call("plugin.remoteList", json!({})).await;
    assert_eq!(listed["result"]["plugins"], json!([]), "{listed}");
    let updates = c.call("plugin.updates", json!({})).await;
    assert_eq!(updates["result"]["offers"], json!([]), "{updates}");
    let logo = json!({ "source": "acme", "plugin": "notes", "version": "1.1.0" });
    let r = c.call("plugin.remoteLogo", logo).await;
    assert_eq!(r["result"], Value::Null, "{r}");
    assert!(nothing_incoming(&data).await);
}

#[tokio::test]
async fn snapshot_and_targets_changed_since_signing_refuse_the_plan() {
    let Setup {
        _tmp,
        _server,
        data,
        folder,
        mut c,
    } = setup(Limits::default()).await;
    break_signatures(&folder, "targets");
    break_signatures(&folder, "snapshot");
    let refused = plan(&mut c, Some("1.0.0")).await;
    // Their hashes no longer match the signed timestamp's: not what was signed, so untrusted,
    // never worded as a network failure.
    assert_eq!(reason(&refused), "source-untrusted", "{refused}");
    // The plan checks the source again in the background: its row says why, unasked.
    let row = row_becomes(&mut c, "untrusted").await;
    assert!(row["message"].is_string(), "{row}");
    // And a check asked for finds the same: it never reuses the copies verified before.
    settle(&mut c, "untrusted").await;
    assert!(nothing_incoming(&data).await);
    let installed = c.call("plugin.installed", json!({})).await;
    assert_eq!(installed["result"]["plugins"], json!([]), "{installed}");
}

#[tokio::test]
async fn a_package_over_the_cap_is_refused_unread_and_nothing_is_kept() {
    let Setup {
        _tmp,
        _server,
        data,
        mut c,
        ..
    } = setup(Limits {
        bytes: 64,
        entries: 100,
    })
    .await;
    let refused = plan(&mut c, None).await;
    assert_eq!(
        refused["error"]["data"],
        json!({ "reason": "too-large", "limit": 64 }),
        "{refused}"
    );
    assert!(nothing_incoming(&data).await);
    let installed = c.call("plugin.installed", json!({})).await;
    assert_eq!(installed["result"]["plugins"], json!([]), "{installed}");
}
