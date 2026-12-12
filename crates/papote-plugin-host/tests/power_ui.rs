//! A power plugin's `ui` files and `frames`, as the host serves them: `plugin.view` hands the
//! shell the declared ui files (modules and style sheets) and nothing else, the catalogue
//! refuses a manifest whose ui file is missing, and the plugin's view carries `ui` only for a
//! grant that records `power`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A fresh folder of plugins for one test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-power-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A power plugin of views only, with a `ui` and a frame.
fn manifest() -> Value {
    json!({
        "id": "skin", "name": "Skin", "version": "1.0.0", "api": 1, "power": true,
        "permissions": { "embed": ["https://grafana.example.com"] },
        "frames": { "https://grafana.example.com": { "allow": ["fullscreen"] } },
        "ui": {
            "module": "ui/start.js",
            "replace": [{ "target": "shell.statusBar", "view": "ui/bar.js", "mode": "wrap" }],
            "styles": ["ui/theme.css"],
            "hooks": { "theme": "write" }
        }
    })
}

/// Writes the plugin `skin` in `root`, with every ui file but those `missing` names.
fn put(root: &Path, manifest: &Value, missing: &[&str]) {
    let dir = root.join("skin");
    std::fs::create_dir_all(dir.join("ui")).unwrap();
    std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
    for file in [
        "ui/start.js",
        "ui/bar.js",
        "ui/theme.css",
        "ui/other.css",
        "ui/other.js",
    ] {
        if !missing.contains(&file) {
            std::fs::write(dir.join(file), format!("/* {file} */")).unwrap();
        }
    }
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// The host over `root`, with `skin` added under a grant whose `power` is as given.
fn host(root: &Path, power: bool) -> Host {
    let (catalog, _) = Catalog::load(&[root.to_owned()]);
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let mut grant = PluginGrant::of(host.found().get("skin").unwrap(), Timestamp(0));
    grant.power = power;
    host.set_added(&ws(), vec![grant]);
    host
}

#[tokio::test]
async fn the_declared_ui_files_are_served_and_nothing_else() {
    let root = folder("serve");
    put(&root, &manifest(), &[]);
    let host = host(&root, true);
    for file in ["ui/start.js", "ui/bar.js", "ui/theme.css"] {
        let source = host.view_source(&ws(), "skin", file).await;
        assert_eq!(source.ok(), Some(format!("/* {file} */")), "{file}");
    }
    // Files of the folder the manifest does not declare, and paths that escape it.
    for path in [
        "ui/other.css",
        "ui/other.js",
        "plugin.json",
        "../skin/ui/theme.css",
        "ui\\bar.js",
    ] {
        let refused = host.view_source(&ws(), "skin", path).await;
        assert!(
            matches!(
                refused,
                Err(PluginError::NotFound { .. } | PluginError::Invalid(_))
            ),
            "{path}: {refused:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_ui_file_refuses_the_manifest() {
    let root = folder("missing");
    put(&root, &manifest(), &["ui/theme.css"]);
    let (catalog, _) = Catalog::load(std::slice::from_ref(&root));
    let refused = catalog
        .get("folder:skin")
        .unwrap()
        .manifest
        .clone()
        .unwrap_err();
    assert!(
        refused.contains("ui file \"ui/theme.css\" does not exist"),
        "{refused}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_view_carries_ui_only_under_a_power_grant() {
    let root = folder("view");
    put(&root, &manifest(), &[]);
    let served = |power: bool| {
        let snapshot = host(&root, power).snapshot(&ws());
        serde_json::to_value(&snapshot.plugins["skin"]).unwrap()
    };
    let power = served(true);
    assert_eq!(power["ui"]["module"], "ui/start.js");
    assert_eq!(power["ui"]["replace"][0]["mode"], "wrap");
    assert_eq!(
        power["frames"],
        json!({ "https://grafana.example.com": { "allow": ["fullscreen"] } })
    );
    // A grant recorded without `power` (added before it existed): no interface changes.
    let plain = served(false);
    assert!(plain["ui"].is_null(), "{plain}");
    assert_eq!(plain["frames"], power["frames"]);
    // Not added: neither.
    let (catalog, _) = Catalog::load(std::slice::from_ref(&root));
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let available = serde_json::to_value(&host.snapshot(&ws()).plugins["skin"]).unwrap();
    assert!(available["ui"].is_null());
    assert_eq!(available["frames"], json!({}));
    let _ = std::fs::remove_dir_all(&root);
}
