//! The store page from real plugin folders: images checked on disk at load (missing, not what
//! their extension says, over the cap, outside the folder), served only when declared, agent
//! files found, `requires` and **required by** across plugins (wiki: Plugin manifest, Store
//! page; Plugin anatomy, Store page).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::{PluginError, PluginHost};
use papote_plugin_host::{Catalog, Host, MAX_IMAGE};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"/>";

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn plugin(root: &Path, id: &str, manifest: Value) -> PathBuf {
    let dir = root.join(id);
    put(&dir, "plugin.json", manifest.to_string().as_bytes());
    dir
}

fn host(root: &Path) -> Host {
    let (catalog, warnings) = Catalog::load(&[root.to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test")
}

fn wiki(root: &Path) -> PathBuf {
    let dir = plugin(
        root,
        "wiki",
        json!({
            "id": "wiki", "name": "Wiki", "version": "1.0.0", "api": 1, "category": "Writing",
            "description": "Pages.",
            "logo": "logo.svg",
            "publisher": { "name": "Papote", "url": "https://papote.dev" },
            "about": "Pages.\n\n![list](shots/list.png)",
            "screenshots": [
                { "path": "shots/list.png", "caption": "The list" },
                { "path": "shots/missing.png", "caption": "Gone" },
                { "path": "shots/fake.png", "caption": "An SVG in disguise" },
                { "path": "shots/huge.webp", "caption": "Too big" }
            ],
            "keywords": ["docs"],
            "license": "MIT",
            "requires": { "files": "^1.0.0", "absent": ">=2.0.0" },
            "agents": ["agents/*.md", "extra/writer.md", "../outside/*.md", "**/*.md"]
        }),
    );
    put(&dir, "logo.svg", SVG);
    put(&dir, "shots/list.png", PNG);
    put(&dir, "shots/fake.png", SVG);
    let mut huge = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
    huge.resize(usize::try_from(MAX_IMAGE).unwrap() + 1, 0);
    put(&dir, "shots/huge.webp", &huge);
    put(&dir, "agents/reviewer.md", b"# Reviewer");
    put(&dir, "agents/editor.md", b"# Editor");
    put(&dir, "agents/notes.txt", b"not an agent");
    put(&dir, "extra/writer.md", b"# Writer");
    put(&dir, "secret.png", PNG);
    put(root, "outside/thief.md", b"# Not ours");
    dir
}

fn files(root: &Path) {
    plugin(
        root,
        "files",
        json!({ "id": "files", "name": "Files", "version": "1.3.0", "api": 1 }),
    );
}

fn reader(root: &Path) {
    plugin(
        root,
        "reader",
        json!({ "id": "reader", "name": "Reader", "version": "0.1.0", "api": 1, "requires": { "wiki": ">=1.0.0" } }),
    );
}

#[tokio::test]
async fn images_the_disk_does_not_back_are_dropped_with_a_warning() {
    let root = folder("load");
    wiki(&root);
    let host = host(&root);
    let snapshot = host.snapshot(&WorkspaceSlug::parse("dev").unwrap());
    let view = snapshot.get("wiki").unwrap();
    assert_eq!(view.logo.as_deref(), Some("logo.svg"));
    assert_eq!(view.category.as_deref(), Some("Writing"));
    assert_eq!(view.publisher.as_ref().unwrap().name, "Papote");
    assert_eq!(view.keywords, ["docs"]);
    assert_eq!(view.warnings.len(), 4, "{:?}", view.warnings);
    // The reader names the agent glob outside the folder; the host the images.
    assert!(
        view.warnings[0].starts_with("agents:") && view.warnings[0].contains("../outside"),
        "{:?}",
        view.warnings
    );
    assert!(
        view.warnings[1].contains("missing.png") && view.warnings[1].contains("does not exist")
    );
    assert!(
        view.warnings[2].contains("not a image/png"),
        "{:?}",
        view.warnings
    );
    assert!(view.warnings[3].contains("over"), "{:?}", view.warnings);

    let d = host.details("wiki").await.unwrap();
    assert_eq!(d.screenshots.len(), 1);
    assert_eq!(d.screenshots[0].path, "shots/list.png");
    assert_eq!(d.about_images, ["shots/list.png"]);
    assert_eq!(
        d.adds.agents,
        ["editor", "reviewer", "writer"],
        "nothing outside, no full glob"
    );
    // The same files, read, as the agents the plugin lends.
    let lent = host.agent_files("wiki").await;
    let paths: Vec<&str> = lent.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(
        paths,
        ["agents/editor.md", "agents/reviewer.md", "extra/writer.md"]
    );
    assert_eq!(lent[1].text.as_deref(), Ok("# Reviewer"));
    assert!(host.agent_files("nobody").await.is_empty());
}

#[tokio::test]
async fn a_missing_logo_or_about_image_is_dropped() {
    let root = folder("missing");
    plugin(
        &root,
        "bare",
        json!({ "id": "bare", "name": "Bare", "version": "1.0.0", "api": 1,
                "logo": "logo.png", "about": "See ![x](nope.png)" }),
    );
    let host = host(&root);
    let d = host.details("bare").await.unwrap();
    assert_eq!((d.logo, d.about), (None, None));
    assert_eq!(d.warnings.len(), 2, "{:?}", d.warnings);
    assert!(host.asset("bare", "logo.png").await.is_err());
}

#[tokio::test]
async fn only_declared_images_are_served_with_the_type_of_their_extension() {
    let root = folder("serve");
    let dir = wiki(&root);
    let host = host(&root);
    let logo = host.asset("wiki", "logo.svg").await.unwrap();
    assert_eq!((logo.mime, logo.bytes.as_slice()), ("image/svg+xml", SVG));
    let shot = host.asset("wiki", "shots/list.png").await.unwrap();
    assert_eq!(shot.mime, "image/png");
    for undeclared in [
        "secret.png",
        "plugin.json",
        "shots/missing.png",
        "shots/fake.png",
        "../wiki/logo.svg",
        "./logo.svg",
        "LOGO.SVG",
        "C:\\Windows\\win.ini",
        "\\\\server\\share\\x.png",
        "agents/reviewer.md",
    ] {
        let r = host.asset("wiki", undeclared).await;
        assert!(
            matches!(r, Err(PluginError::NotFound { .. })),
            "{undeclared}: {r:?}"
        );
    }
    // A declared image swapped for something else after load is refused at read time.
    put(
        &dir,
        "shots/list.png",
        b"<html><script>alert(1)</script></html>",
    );
    let r = host.asset("wiki", "shots/list.png").await;
    assert!(matches!(r, Err(PluginError::Unavailable(_))), "{r:?}");
    std::fs::remove_file(dir.join("logo.svg")).unwrap();
    assert!(host.asset("wiki", "logo.svg").await.is_err());
    assert!(matches!(
        host.asset("nope", "logo.svg").await,
        Err(PluginError::NotFound { .. })
    ));
}

#[tokio::test]
async fn requires_and_required_by_across_the_plugins_found() {
    let root = folder("deps");
    wiki(&root);
    files(&root);
    reader(&root);
    let host = host(&root);
    let d = host.details("wiki").await.unwrap();
    let files = d.requires.iter().find(|r| r.plugin == "files").unwrap();
    assert_eq!(
        (files.installed, files.version.as_deref(), files.satisfied),
        (true, Some("1.3.0"), Some(true))
    );
    let absent = d.requires.iter().find(|r| r.plugin == "absent").unwrap();
    assert_eq!((absent.installed, absent.satisfied), (false, None));
    assert_eq!(d.required_by.len(), 1);
    assert_eq!(d.required_by[0].plugin, "reader");
    assert!(host.details("nope").await.is_err());
}

#[tokio::test]
async fn a_refused_manifest_has_no_store_page() {
    let root = folder("refused");
    put(&root.join("broken"), "plugin.json", b"{ not json");
    let host = host(&root);
    let r = host.details("folder:broken").await;
    assert!(matches!(r, Err(PluginError::Unavailable(_))), "{r:?}");
    let r = host.asset("folder:broken", "logo.svg").await;
    assert!(matches!(r, Err(PluginError::Unavailable(_))), "{r:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_out_of_the_folder_is_dropped() {
    let root = folder("link");
    let dir = plugin(
        &root,
        "linky",
        json!({ "id": "linky", "name": "Linky", "version": "1.0.0", "api": 1,
                "screenshots": [{ "path": "shot.png", "caption": "" }] }),
    );
    put(&root, "elsewhere.png", PNG);
    std::os::unix::fs::symlink(root.join("elsewhere.png"), dir.join("shot.png")).unwrap();
    let d = host(&root).details("linky").await.unwrap();
    assert!(d.screenshots.is_empty());
    assert!(d.warnings[0].contains("outside"), "{:?}", d.warnings);
}
