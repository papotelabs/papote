//! Over the WebSocket: who vouches for a plan from a source. The publisher a confirmation names
//! (`source.publisher`) is the one the source's signed record gives the version planned, never
//! the package's own `plugin.json`, which can claim to be Papote's; `details.publisher` stays
//! the manifest's word. A "reviewed" flag signed by a source other than the Papote catalogue is
//! not shown. A plan from a file has no signed publisher to offer.

use crate::common;
use crate::source_install_ws::{Setup, new_repository, package, setup_over};

use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::Channel;
use papote_artifacts::repo::Change;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// `notes` at `version`, whose manifest says it is published by Papote.
fn lying_manifest(version: &str) -> Value {
    json!({ "id": "notes", "name": "Notes", "version": version, "api": 1,
            "description": "Short notes", "publisher": { "name": "Papote" } })
}

/// A repository offering `notes` 1.0.0, whose signed record names no publisher, and 1.1.0,
/// signed as published by Acme and reviewed; both manifests say Papote. Its folder and root.
async fn lying_repository(dir: &Path) -> (PathBuf, Vec<u8>) {
    let (repo, keys) = new_repository(dir).await;
    for (version, publisher) in [("1.0.0", None), ("1.1.0", Some("Acme"))] {
        let zip = dir.join(format!("notes-{version}.zip"));
        package(&zip, &lying_manifest(version));
        let checks = PluginChecks {
            publisher: publisher.map(str::to_owned),
            reviewed: publisher.is_some(),
            ..PluginChecks::default()
        };
        add_plugin(&repo, &keys, &zip, Channel::Stable, &checks, false)
            .await
            .unwrap();
    }
    // 1.0.0's record re-signed without the publisher `add-plugin` copied from its manifest.
    let repository = repo.load().await.unwrap();
    let mut change = Change::keeping(&repository);
    let target = change
        .targets
        .get_mut("plugins/notes/1.0.0/notes-1.0.0.zip")
        .unwrap();
    assert!(target.custom.remove("publisher").is_some());
    repo.commit(repository, change, &keys).await.unwrap();
    let root = std::fs::read(repo.root_path()).unwrap();
    (repo.dir().to_path_buf(), root)
}

async fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let (folder, root) = lying_repository(tmp.path()).await;
    setup_over(tmp, folder, root).await
}

async fn source_plan(c: &mut common::Client, version: Option<&str>) -> Value {
    let mut ask = json!({ "source": "acme", "plugin": "notes" });
    if let Some(version) = version {
        ask["version"] = json!(version);
    }
    let reply = c.call("plugin.sourcePlan", ask).await;
    assert!(reply["result"]["planId"].is_string(), "{reply}");
    reply["result"].clone()
}

#[tokio::test]
async fn the_signed_publisher_is_named_not_the_manifest_s() {
    let Setup {
        _tmp,
        _server,
        mut c,
        mut other,
        ..
    } = setup().await;

    // A new install of 1.1.0: signed by Acme, though its manifest says Papote.
    let r = source_plan(&mut c, None).await;
    assert_eq!(r["plan"]["kind"], "new", "{r}");
    assert_eq!(r["source"]["publisher"], "Acme", "{r}");
    assert_eq!(
        r["details"]["publisher"]["name"], "Papote",
        "the manifest's own word"
    );
    assert_eq!(
        r["source"]["reviewed"], false,
        "reviewed is signed, but by a source that is not the Papote catalogue"
    );

    // 1.0.0's record names no publisher: none is vouched for, whatever its manifest claims.
    let r = source_plan(&mut c, Some("1.0.0")).await;
    assert_eq!(r["source"]["publisher"], Value::Null, "{r}");
    assert_eq!(r["details"]["publisher"]["name"], "Papote");
    assert_eq!(r["source"]["reviewed"], false);

    // Installed, then the update to 1.1.0: its own record's publisher again.
    let done = c
        .call("plugin.install", json!({ "planId": r["planId"] }))
        .await;
    assert_eq!(done["result"]["version"], "1.0.0", "{done}");
    other.notification("plugin.installedChanged").await;
    let r = source_plan(&mut c, None).await;
    assert_eq!(r["plan"]["kind"], "update", "{r}");
    assert_eq!(r["source"]["publisher"], "Acme", "{r}");
    assert_eq!(r["details"]["publisher"]["name"], "Papote");
    assert_eq!(r["source"]["reviewed"], false);
}

#[tokio::test]
async fn a_plan_from_a_file_has_no_signed_publisher_to_offer() {
    let Setup {
        _tmp,
        _server,
        dir,
        mut c,
        ..
    } = setup().await;
    let zip = dir.join("by-hand.zip");
    package(&zip, &lying_manifest("1.0.0"));
    let plan = c
        .call(
            "plugin.installPlan",
            json!({ "path": zip.display().to_string(), "mode": "copy" }),
        )
        .await;
    let r = &plan["result"];
    assert_eq!(r["origin"]["kind"], "file", "{plan}");
    assert_eq!(r["details"]["publisher"]["name"], "Papote");
    assert!(r.get("source").is_none(), "{plan}");
}
