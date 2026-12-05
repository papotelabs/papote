//! The slots Files needs, served on `workspace/<slug>/plugins`: an added plugin's panes,
//! commands, menu items, viewers, search providers and link schemes are in its view, with the
//! `workspaceHas` facts of its `when` read in the workspace folder and published again when
//! the folder changes. A plugin not added serves none of it. Nothing is started.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_core::view::{PatchOp, Topic};
use papote_plugin_host::{Catalog, Host};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// `files` (added) and `other` (the same contributions, not added), native: nothing starts.
fn host(dir: &Path) -> (Host, Arc<RecordingSink>) {
    let plugins = dir.join("plugins");
    for id in ["files", "other"] {
        let folder = plugins.join(id);
        std::fs::create_dir_all(folder.join("views")).unwrap();
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        std::fs::write(folder.join("bin").join("files"), b"").unwrap();
        for view in ["tab.js", "explorer.js", "image.js"] {
            std::fs::write(folder.join("views").join(view), b"").unwrap();
        }
        let m = json!({
            "id": id, "name": id, "version": "1.0.0", "api": 1,
            "offer": { "tree-row": { "kind": "menu", "context": { "path": "string", "dir": "bool" } } },
            "power": true,
            "backend": { "kind": "native", "run": ["./bin/files"] },
            "contribute": {
                "shell.tab": [{ "id": id, "title": "Files", "view": "views/tab.js" }],
                "shell.pane": [{ "id": "explorer", "title": "Explorer", "bar": format!("tab:{id}"),
                    "view": "views/explorer.js", "when": { "workspaceHas": ["src/", "Cargo.toml"] } }],
                "shell.command": [{ "id": "open", "title": "Go to file", "keys": "Mod+P",
                    "handler": "quickOpen" }],
                "shell.menu": [{ "id": "open", "place": format!("{id}.tree-row"),
                    "command": "open", "when": { "workspaceHas": [".git/"] } }],
                "shell.viewer": [{ "id": "image", "title": "Image",
                    "match": { "mime": ["image/*"] }, "view": "views/image.js" }],
                "shell.search": [{ "id": "files", "title": "Files", "handler": "search" }],
                "shell.link": [{ "scheme": id, "handler": "resolveLinks" }]
            }
        });
        std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
    }
    let (catalog, warnings) = Catalog::load(&[plugins]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::new(catalog, sink.clone(), "0.0.0-test");
    let grants = host
        .found()
        .valid
        .iter()
        .filter(|m| m.id.as_str() == "files")
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    (host, sink)
}

fn facts(pairs: &[(&str, bool)]) -> BTreeMap<String, bool> {
    pairs.iter().map(|(p, b)| ((*p).to_owned(), *b)).collect()
}

/// The `workspaceHas` of each plugin published since `from`.
fn published(sink: &RecordingSink, from: usize) -> Vec<(String, Value)> {
    sink.ops()
        .into_iter()
        .skip(from)
        .filter(|(t, _)| *t == Topic::Plugins(ws()))
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } => {
                let path = serde_json::to_value(path).unwrap();
                // Whole views only: a patch inside one (its `settings`) is left out.
                if path.as_array()?.len() != 2 {
                    return None;
                }
                Some((path[1].as_str()?.to_owned(), value["workspaceHas"].clone()))
            }
            PatchOp::Append { .. } => None,
        })
        .collect()
}

#[tokio::test]
async fn an_added_plugin_serves_the_new_slots() {
    let dir = tempfile::tempdir().unwrap();
    let (host, _) = host(dir.path());
    let snap = host.snapshot(&ws());
    let files = snap.get("files").unwrap();
    assert_eq!(files.panes[0].bar, "tab:files");
    assert_eq!(files.commands[0].keys.0, ["Mod+P"]);
    assert_eq!(files.menus[0].place, "files.tree-row");
    assert_eq!(files.menu_places[0].place, "files.tree-row");
    assert_eq!(files.menu_places[0].context, ["dir", "path"]);
    assert_eq!(files.viewers[0].view, "views/image.js");
    assert_eq!(files.search[0].handler, "search");
    assert_eq!(files.links[0].scheme, "files");
    // Without a folder, no path exists.
    let none = [("src/", false), ("Cargo.toml", false), (".git/", false)];
    assert_eq!(files.workspace_has, facts(&none));

    let other = snap.get("other").unwrap();
    assert!(other.panes.is_empty() && other.commands.is_empty() && other.menus.is_empty());
    assert!(other.menu_places.is_empty());
    assert!(other.viewers.is_empty() && other.search.is_empty() && other.links.is_empty());
    assert!(other.workspace_has.is_empty());

    // The pane's view may be fetched: it is declared.
    let explorer = host.view_source(&ws(), "files", "views/explorer.js").await;
    assert!(explorer.is_ok(), "{explorer:?}");
}

#[tokio::test]
async fn workspace_has_follows_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (host, sink) = host(dir.path());
    let work = dir.path().join("work");
    std::fs::create_dir_all(work.join("src")).unwrap();
    std::fs::write(work.join(".git"), b"gitdir: elsewhere").unwrap();

    let from = sink.ops().len();
    host.set_workspace_folder(&ws(), Some(work));
    let want = json!({ "src/": true, "Cargo.toml": false, ".git/": false });
    assert_eq!(published(&sink, from), [("files".to_owned(), want)]);

    // Another folder, holding all three: published again.
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("src")).unwrap();
    std::fs::create_dir_all(elsewhere.join(".git")).unwrap();
    std::fs::write(elsewhere.join("Cargo.toml"), b"").unwrap();
    let from = sink.ops().len();
    host.set_workspace_folder(&ws(), Some(elsewhere));
    let all = json!({ "src/": true, "Cargo.toml": true, ".git/": true });
    assert_eq!(published(&sink, from), [("files".to_owned(), all)]);
}
