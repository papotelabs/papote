//! `requiredBy` on the `workspace/<slug>/plugins` topic: the added plugins of the workspace
//! that require a plugin, so the shell knows before **Remove** that it would be refused. Kept
//! current by the whole-view patches. The plugins have no backend: no Node needed.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::{PluginGrant, PluginRef, check_remove};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::paths;
use papote_core::time::Timestamp;
use papote_core::view::{PatchOp, Topic};
use papote_plugin_host::{Catalog, Host};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

/// `files`; `git` and `blame` requiring it; `lone` requiring nothing.
fn host(dir: &Path) -> (Host, Arc<RecordingSink>) {
    let write = |id: &str, requires: Value| {
        std::fs::create_dir_all(dir.join(id)).unwrap();
        let m = json!({ "id": id, "name": id.to_uppercase(), "version": "1.0.0", "api": 1,
            "requires": requires });
        std::fs::write(dir.join(id).join("plugin.json"), m.to_string()).unwrap();
    };
    write("files", json!({}));
    write("git", json!({ "files": "^1.0.0" }));
    write("blame", json!({ "files": "*", "git": "*" }));
    write("lone", json!({}));
    let (catalog, warnings) = Catalog::load(&[dir.to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    (Host::new(catalog, sink.clone(), "0.0.0-test"), sink)
}

fn grants(host: &Host, ids: &[&str]) -> Vec<PluginGrant> {
    let found = host.found();
    ids.iter()
        .map(|id| PluginGrant::of(found.get(id).unwrap(), Timestamp(1)))
        .collect()
}

fn named(id: &str) -> PluginRef {
    PluginRef {
        id: id.into(),
        name: Some(id.to_uppercase()),
    }
}

fn required_by(host: &Host, ws: &WorkspaceSlug, id: &str) -> Vec<PluginRef> {
    host.snapshot(ws).get(id).unwrap().required_by.clone()
}

/// The last whole view set for `key` on `ws`'s topic since op `from`.
fn last_view(sink: &RecordingSink, ws: &WorkspaceSlug, key: &str, from: usize) -> Option<Value> {
    sink.ops()[from..]
        .iter()
        .filter(|(topic, _)| *topic == Topic::Plugins(ws.clone()))
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } if *path == paths::plugin(key) => Some(value.clone()),
            _ => None,
        })
        .next_back()
}

#[test]
fn required_by_lists_the_added_dependents_and_follows_each_change() {
    let dir = tempfile::tempdir().unwrap();
    let (host, sink) = host(dir.path());
    let (dev, other) = (slug("dev"), slug("other"));

    // Nothing added: nothing requires anything here.
    assert!(required_by(&host, &dev, "files").is_empty());
    let wire = serde_json::to_value(host.snapshot(&dev)).unwrap();
    assert_eq!(wire["plugins"]["files"]["requiredBy"], json!([]));

    // git added (with files): files is required by git, and its view is set again though its
    // own grant did not change.
    host.set_added(&dev, grants(&host, &["files"]));
    let from = sink.ops().len();
    host.set_added(&dev, grants(&host, &["files", "git"]));
    assert_eq!(required_by(&host, &dev, "files"), [named("git")]);
    let files = last_view(&sink, &dev, "files", from).expect("files is set again");
    assert_eq!(files["requiredBy"], json!([{ "id": "git", "name": "GIT" }]));
    assert!(
        last_view(&sink, &dev, "lone", from).is_none(),
        "unconcerned plugins are not set"
    );

    // blame too, in the order added; git is now required by blame.
    host.set_added(&dev, grants(&host, &["files", "git", "blame"]));
    assert_eq!(
        required_by(&host, &dev, "files"),
        [named("git"), named("blame")]
    );
    assert_eq!(required_by(&host, &dev, "git"), [named("blame")]);
    assert!(required_by(&host, &dev, "blame").is_empty());

    // The snapshot agrees with the rule that refuses the remove.
    let added = grants(&host, &["files", "git", "blame"]);
    assert!(check_remove(&host.found(), &added, "git").is_err());
    assert!(check_remove(&host.found(), &added, "blame").is_ok());

    // Another workspace is apart.
    assert!(required_by(&host, &other, "files").is_empty());

    // blame removed: git and files are set again, each with what still requires it.
    let from = sink.ops().len();
    host.set_added(&dev, grants(&host, &["files", "git"]));
    let git = last_view(&sink, &dev, "git", from).expect("git is set again");
    assert_eq!(git["requiredBy"], json!([]));
    let files = last_view(&sink, &dev, "files", from).expect("files is set again");
    assert_eq!(files["requiredBy"], json!([{ "id": "git", "name": "GIT" }]));
}

#[test]
fn a_dependent_no_longer_found_requires_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (host, _sink) = host(dir.path());
    let dev = slug("dev");
    // A grant whose folder is gone: its manifest cannot be read, so it requires nothing.
    let mut ghost = grants(&host, &["lone"]).remove(0);
    ghost.plugin = PluginId::parse("ghost").unwrap();
    let mut added = grants(&host, &["files"]);
    added.push(ghost);
    host.set_added(&dev, added);
    assert!(required_by(&host, &dev, "files").is_empty());
    assert!(required_by(&host, &dev, "ghost").is_empty());
}
