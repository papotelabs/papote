//! A plugin's view serves `host` from its grant (wiki: Screenshot plugin, piece 1): what the
//! person granted when adding it, never what the manifest asks today; empty when not added.
//! The header status item, the event command and `global` are served as written. Nothing is
//! started: the plugin has no backend.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::host::HostCapability;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

/// The Screenshot plugin of the wiki's sketch, found and added to `dev` only.
fn host(dir: &Path, grant_host: Vec<HostCapability>) -> Host {
    let folder = dir.join("plugins").join("screenshot");
    std::fs::create_dir_all(folder.join("views")).unwrap();
    std::fs::write(folder.join("views").join("camera.js"), b"").unwrap();
    let manifest = json!({
        "id": "screenshot", "name": "Screenshot", "category": "Tools", "version": "1.0.0", "api": 1,
        "permissions": { "host": ["capture.window", "capture.screen", "clipboard.write", "globalKey"] },
        "contribute": {
            "shell.status": [{ "id": "camera", "title": "Screenshot", "icon": "camera", "area": "header", "view": "views/camera.js" }],
            "shell.command": [{ "id": "capture", "title": "Take a screenshot", "keys": "Alt+P", "global": true, "event": "capture" }]
        }
    });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let mut grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    grant.permissions.host = grant_host;
    host.set_added(&slug("dev"), vec![grant]);
    host
}

#[tokio::test]
async fn an_added_plugin_serves_its_granted_host_list() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path(), HostCapability::ALL[..4].to_vec());
    let snap = host.snapshot(&slug("dev"));
    let view = snap.get("screenshot").unwrap();
    assert_eq!(view.host, HostCapability::ALL[..4]);
    let served = serde_json::to_value(view).unwrap();
    assert_eq!(
        served["host"],
        json!([
            "capture.window",
            "capture.screen",
            "clipboard.write",
            "globalKey"
        ])
    );
    assert_eq!(served["status"][0]["area"], "header");
    assert_eq!(served["status"][0]["view"], "views/camera.js");
    let command = &served["commands"][0];
    assert_eq!(
        (&command["event"], &command["global"], &command["keys"]),
        (&json!("capture"), &json!(true), &json!(["Alt+P"]))
    );
}

#[tokio::test]
async fn the_grant_wins_over_a_manifest_that_asks_for_more() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path(), vec![HostCapability::CaptureWindow]);
    let snap = host.snapshot(&slug("dev"));
    let view = snap.get("screenshot").unwrap();
    assert_eq!(view.host, [HostCapability::CaptureWindow]);
}

#[tokio::test]
async fn a_plugin_not_added_serves_none() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path(), HostCapability::ALL[..4].to_vec());
    let snap = host.snapshot(&slug("other"));
    let view = snap.get("screenshot").unwrap();
    assert!(view.added.is_none());
    assert!(view.host.is_empty());
    assert!(view.commands.is_empty() && view.status.is_empty());
}
