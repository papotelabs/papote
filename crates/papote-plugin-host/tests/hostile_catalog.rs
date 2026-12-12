//! Finding plugins in a folder someone else filled: two plugins claiming one id, a manifest
//! over the size cap, a view that is missing or leads outside the plugin's folder, a refused
//! manifest whose folder is named like another plugin's id (wiki: Plugin runtime, As built in
//! the MVP: the plugin host; Plugin manifest, Names).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::view::PluginState;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A fresh folder of plugins for one test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-catalog-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A plugin of views only (no backend), with a tab whose view is `views/tab.js`.
fn manifest(id: &str) -> Value {
    json!({
        "id": id, "name": id, "version": "1.0.0", "api": 1,
        "contribute": { "shell.tab": [{ "id": "main", "title": "Main", "icon": "box", "view": "views/tab.js" }] }
    })
}

fn put(root: &Path, folder: &str, manifest: &str, with_view: bool) {
    let dir = root.join(folder);
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("plugin.json"), manifest).unwrap();
    if with_view {
        std::fs::write(dir.join("views/tab.js"), format!("// {folder}")).unwrap();
    }
}

fn host(catalog: Catalog) -> Host {
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    add_all(&host, &ws());
    host
}

/// Adds every plugin found to `ws`, as the person would from the shell.
fn add_all(host: &Host, ws: &WorkspaceSlug) {
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(ws, grants);
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

#[tokio::test]
async fn hostile_folders_are_refused_one_by_one_and_the_rest_is_found() {
    let root = folder("mixed");
    put(&root, "a-first", &manifest("dup").to_string(), true);
    put(&root, "b-second", &manifest("dup").to_string(), true);
    put(
        &root,
        "big",
        &format!("{}{}", " ".repeat(1024 * 1024), manifest("big")),
        true,
    );
    put(&root, "noview", &manifest("noview").to_string(), false);
    put(&root, "reserved", &manifest("papote").to_string(), true);
    put(&root, "plüg-ïn", "{ not json", true);
    put(&root, "good", &manifest("good").to_string(), true);
    std::fs::write(root.join("stray.txt"), "not a plugin").unwrap();
    std::fs::create_dir_all(root.join("empty")).unwrap();

    let (catalog, warnings) = Catalog::load(&[root.clone(), root.join("missing")]);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let refused = |key: &str| catalog.get(key).unwrap().manifest.clone().unwrap_err();
    assert!(catalog.get("dup").unwrap().manifest.is_ok());
    let second = catalog
        .entries
        .iter()
        .find(|e| e.folder == "b-second")
        .unwrap();
    assert!(
        second
            .manifest
            .as_ref()
            .unwrap_err()
            .contains("already used")
    );
    assert!(
        refused("folder:big").contains("bytes"),
        "{}",
        refused("folder:big")
    );
    assert!(refused("folder:noview").contains("does not exist"));
    assert!(refused("folder:reserved").contains("reserved"));
    assert!(catalog.get("folder:plüg-ïn").unwrap().manifest.is_err());
    assert!(catalog.get("good").unwrap().manifest.is_ok());
    assert!(catalog.get("stray.txt").is_none() && catalog.get("empty").is_none());

    let host = host(catalog);
    let snap = host.snapshot(&ws());
    assert_eq!(snap.get("good").unwrap().state, PluginState::NoBackend);
    assert_eq!(snap.get("folder:big").unwrap().state, PluginState::Failed);
    let source = host
        .view_source(&ws(), "dup", "views/tab.js")
        .await
        .unwrap();
    assert_eq!(source, "// a-first", "the first folder keeps the id");
    let _ = std::fs::remove_dir_all(&root);
}

/// Wiki row 112: a refused manifest is keyed `folder:<name>`, never its bare folder name.
#[test]
fn a_refused_manifest_is_keyed_folder_and_its_name() {
    let root = folder("keys");
    put(&root, "a-first", &manifest("dup").to_string(), true);
    put(&root, "b-second", &manifest("dup").to_string(), true);
    put(&root, "broken", "{ not json", true);
    let (catalog, _) = Catalog::load(std::slice::from_ref(&root));
    let keys: Vec<String> = catalog.entries.iter().map(|e| e.key()).collect();
    assert_eq!(keys, ["dup", "folder:b-second", "folder:broken"]);
    assert!(
        catalog.get("broken").is_none(),
        "never the bare folder name"
    );
    assert!(
        catalog.get("b-second").is_none(),
        "never the bare folder name"
    );
    assert!(catalog.get("folder:broken").unwrap().manifest.is_err());
    let _ = std::fs::remove_dir_all(&root);
}

/// Wiki row 112: a broken folder named `demo` beside a valid plugin whose id is `demo`. The
/// valid one keeps `demo` and takes its calls; the broken one is listed under `folder:demo`
/// with its error and takes no call under either key.
#[tokio::test]
async fn a_refused_folder_named_like_a_plugin_id_does_not_hide_that_plugin() {
    let root = folder("shadow");
    put(&root, "demo", "{ broken", true);
    put(&root, "zz-real-demo", &manifest("demo").to_string(), true);
    let (catalog, _) = Catalog::load(std::slice::from_ref(&root));
    let host = host(catalog);
    let source = host.view_source(&ws(), "demo", "views/tab.js").await;
    assert_eq!(source.ok().as_deref(), Some("// zz-real-demo"));

    let snap = host.snapshot(&ws());
    let keys: Vec<&str> = snap.plugins.keys().map(String::as_str).collect();
    assert_eq!(keys, ["demo", "folder:demo"], "both are listed");
    assert_eq!(snap.get("demo").unwrap().state, PluginState::NoBackend);
    assert_eq!(snap.get("demo").unwrap().error, None);
    let broken = snap.get("folder:demo").unwrap();
    assert_eq!(broken.id, "folder:demo");
    assert_eq!(broken.name, "demo");
    assert_eq!(broken.state, PluginState::Failed);
    assert!(broken.error.is_some());

    let unavailable = |r: Result<(), PluginError>| matches!(r, Err(PluginError::Unavailable(_)));
    let key = "folder:demo";
    assert!(unavailable(
        host.view_source(&ws(), key, "views/tab.js")
            .await
            .map(|_| ())
    ));
    assert!(unavailable(
        host.call_handler(&ws(), key, "roll", Value::Null)
            .await
            .map(|_| ())
    ));
    assert!(unavailable(
        host.refresh_status(&ws(), key, "x").await.map(|_| ())
    ));
    assert!(unavailable(host.restart(&ws(), key).await));
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn views_are_only_the_declared_files_inside_the_folder() {
    let root = folder("views");
    put(&root, "good", &manifest("good").to_string(), true);
    let (catalog, _) = Catalog::load(std::slice::from_ref(&root));
    let host = host(catalog);
    for path in [
        "views/../plugin.json",
        "views\\tab.js",
        "./views/../views/tab.js",
        "views/tab.js::$DATA",
        "views/Tab.js",
        "views/tab.js.",
        "views/tab.js ",
        "/views/tab.js",
        "C:/Windows/win.ini",
        "plugin.json",
    ] {
        let refused = host.view_source(&ws(), "good", path).await;
        assert!(
            matches!(
                refused,
                Err(PluginError::Invalid(_) | PluginError::NotFound { .. })
            ),
            "{path:?}: {refused:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// A declared view that is a symbolic link to a file outside the folder: the manifest passes
/// (the link is a file), but the host must not hand the outside file to the shell. Making a
/// link needs a privilege on Windows (Developer Mode); without it the case cannot be built.
#[tokio::test]
async fn a_view_linked_outside_the_folder_is_refused() {
    let root = folder("link");
    let outside = root.join("secret.js");
    std::fs::write(&outside, "// outside").unwrap();
    let dir = root.join("plugins/linky");
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("plugin.json"), manifest("linky").to_string()).unwrap();
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&outside, dir.join("views/tab.js"));
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&outside, dir.join("views/tab.js"));
    if let Err(e) = linked {
        eprintln!("skipped: cannot make a symbolic link here ({e})");
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let (catalog, _) = Catalog::load(&[root.join("plugins")]);
    assert!(catalog.get("linky").unwrap().manifest.is_ok());
    let refused = host(catalog)
        .view_source(&ws(), "linky", "views/tab.js")
        .await;
    assert!(
        matches!(refused, Err(PluginError::Invalid(_))),
        "{refused:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_view_over_the_size_cap_is_refused() {
    let root = folder("bigview");
    put(&root, "heavy", &manifest("heavy").to_string(), false);
    let view = root.join("heavy/views/tab.js");
    let cap = papote_plugin_host::MAX_VIEW as usize;
    std::fs::write(&view, "x".repeat(cap)).unwrap();
    let (catalog, _) = Catalog::load(std::slice::from_ref(&root));
    let host = host(catalog);
    assert_eq!(
        host.view_source(&ws(), "heavy", "views/tab.js")
            .await
            .unwrap()
            .len(),
        cap
    );
    std::fs::write(&view, "x".repeat(cap + 1)).unwrap();
    let over = host.view_source(&ws(), "heavy", "views/tab.js").await;
    assert!(matches!(over, Err(PluginError::Invalid(_))), "{over:?}");
    let _ = std::fs::remove_dir_all(&root);
}
