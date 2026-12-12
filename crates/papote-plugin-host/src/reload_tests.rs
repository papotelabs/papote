//! **Reload** in the host: the manifest is read again into the catalogue, a broken or renamed
//! one is refused with the plugin left as it was, and the slot is replaced with its open views.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::host::{Host, lock};
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::view::paths;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_core::view::PatchOp;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn manifest(id: &str, name: &str, version: &str) -> Value {
    json!({ "id": id, "name": name, "version": version, "api": 1 })
}

fn write(dir: &Path, folder: &str, m: &Value) {
    let folder = dir.join("plugins").join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
}

/// A host over `<dir>/plugins`, `notes` added to `dev`.
fn host(dir: &Path) -> (Host, Arc<RecordingSink>) {
    write(dir, "notes", &manifest("notes", "Notes", "1.0.0"));
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::new(catalog, sink.clone(), "0.0.0-test");
    let grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    host.set_added(&ws(), vec![grant]);
    (host, sink)
}

fn name_of(host: &Host, id: &str) -> String {
    host.found().get(id).map(|m| m.name.clone()).unwrap()
}

/// The last view of `key` published on the workspace's topic.
fn last_view(sink: &RecordingSink, key: &str) -> Value {
    let path = paths::plugin(key);
    sink.ops()
        .into_iter()
        .rev()
        .find_map(|(_, op)| match op {
            PatchOp::Set { path: p, value } if p == path => Some(value),
            _ => None,
        })
        .unwrap()
}

#[tokio::test]
async fn a_reload_reads_the_rebuilt_manifest_and_publishes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (host, sink) = host(dir.path());
    write(dir.path(), "notes", &manifest("notes", "Notes 2", "1.1.0"));
    let id = host.reread("notes").await.unwrap();
    assert_eq!(id.as_str(), "notes");
    assert_eq!(name_of(&host, "notes"), "Notes 2");
    host.reloaded(&id);
    let view = last_view(&sink, "notes");
    assert_eq!(view["name"], "Notes 2");
    assert_eq!(view["version"], "1.1.0");
}

#[tokio::test]
async fn a_manifest_that_no_longer_reads_leaves_the_plugin_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (host, _sink) = host(dir.path());
    let folder = dir.path().join("plugins/notes");
    std::fs::write(folder.join("plugin.json"), "{ not json").unwrap();
    let refused = host.reread("notes").await;
    assert!(
        matches!(refused, Err(PluginError::Invalid(_))),
        "{refused:?}"
    );
    assert_eq!(name_of(&host, "notes"), "Notes");
}

#[tokio::test]
async fn a_new_id_is_refused_until_papote_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let (host, _sink) = host(dir.path());
    write(dir.path(), "notes", &manifest("jotter", "Jotter", "1.0.0"));
    let refused = host.reread("notes").await;
    assert!(
        matches!(refused, Err(PluginError::Invalid(_))),
        "{refused:?}"
    );
    assert!(host.found().get("jotter").is_none());
    assert_eq!(name_of(&host, "notes"), "Notes");
}

#[tokio::test]
async fn a_refused_folder_that_reads_now_takes_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("plugins/later");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("plugin.json"), "{").unwrap();
    let (host, sink) = host(dir.path());
    assert!(host.found().refused.contains_key("folder:later"));
    write(dir.path(), "later", &manifest("later", "Later", "1.0.0"));
    let id = host.reread("folder:later").await.unwrap();
    assert_eq!(id.as_str(), "later");
    assert!(host.found().refused.is_empty());
    // The old key leaves the snapshot.
    assert_eq!(last_view(&sink, "folder:later"), Value::Null);
}

#[tokio::test]
async fn the_new_slot_keeps_the_views_open_in_the_shell() {
    let dir = tempfile::tempdir().unwrap();
    let (host, _sink) = host(dir.path());
    host.view_opened(&ws(), "notes");
    let old = host.inner.existing(&ws(), "notes").unwrap();
    write(dir.path(), "notes", &manifest("notes", "Notes 2", "1.1.0"));
    let id = host.reread("notes").await.unwrap();
    host.reloaded(&id);
    assert!(lock(&old.state).removed);
    let new = host.inner.existing(&ws(), "notes").unwrap();
    assert!(!Arc::ptr_eq(&old, &new));
    assert_eq!(new.manifest.name, "Notes 2");
    assert_eq!(lock(&new.state).busy.views(), 1);
    // Its view closes on the new slot.
    host.view_closed(&ws(), "notes");
    assert_eq!(lock(&new.state).busy.views(), 0);
}

#[tokio::test]
async fn a_reload_of_an_installed_version_checks_its_id_and_version_as_the_load_does() {
    use crate::installed::{Candidate, InstalledStore, set_writable};
    use papote_core::plugin::install::InstallOrigin;
    use papote_core::plugin::install_plan::InstallScope;
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    let unpacked = tmp.path().join("unpacked");
    std::fs::create_dir_all(&unpacked).unwrap();
    let m = manifest("notes", "Notes", "1.0.0");
    std::fs::write(unpacked.join("plugin.json"), m.to_string()).unwrap();
    let candidate = Candidate {
        dir: unpacked,
        origin: InstallOrigin::File {
            path: "C:/notes.zip".into(),
        },
        package_sha256: None,
    };
    let (found, local) = (Default::default(), Default::default());
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: "0.1.0",
        papote_range: None,
    };
    let plan = store.plan(&candidate, &scope).unwrap();
    let applied = store
        .apply(&candidate, &plan, &scope, Timestamp(1))
        .unwrap();
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");

    // The installed folder's manifest edited by hand to say another version.
    let file = applied.dir.join("plugin.json");
    set_writable(&file, true).unwrap();
    std::fs::write(&file, manifest("notes", "Notes", "9.9.9").to_string()).unwrap();
    let refused = host.reread("notes").await.unwrap_err();
    assert!(
        refused.to_string().contains("installed as notes 1.0.0"),
        "{refused}"
    );
    assert_eq!(host.found().get("notes").unwrap().version, "1.0.0");
}
