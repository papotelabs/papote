//! An installed plugin's change swapped into the catalogue: an install, an update and its Undo
//! replace the entry and its slot, a removal drops it, and a local plugin of the id keeps
//! running, only its `shadows` changed.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::host::{Host, lock};
use crate::installed::{Candidate, InstalledStore};
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::install::{InstallOrigin, PluginOrigin};
use papote_core::plugin::install_package::InstalledNow;
use papote_core::plugin::install_plan::InstallScope;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::paths;
use papote_core::time::Timestamp;
use papote_core::view::PatchOp;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn id() -> PluginId {
    PluginId::parse("notes").unwrap()
}

fn write(dir: &Path, version: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let m =
        json!({ "id": "notes", "name": format!("Notes {version}"), "version": version, "api": 1 });
    std::fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
}

/// Installs `notes` `version` into `store`; what the host is told.
fn install(store: &InstalledStore, tmp: &Path, version: &str) -> InstalledNow {
    let dir = tmp.join(format!("unpacked-{version}"));
    write(&dir, version);
    let candidate = Candidate {
        dir,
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
    now(store, applied.dir)
}

fn now(store: &InstalledStore, dir: std::path::PathBuf) -> InstalledNow {
    InstalledNow {
        dir,
        record: store.record("notes").unwrap(),
    }
}

fn host(catalog: Catalog) -> (Host, Arc<RecordingSink>) {
    let sink = Arc::new(RecordingSink::default());
    (Host::new(catalog, sink.clone(), "0.0.0-test"), sink)
}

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

fn version_found(host: &Host) -> Option<String> {
    host.found().get("notes").map(|m| m.version.clone())
}

#[tokio::test]
async fn an_update_and_its_undo_replace_the_entry_and_its_slot() {
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    install(&store, tmp.path(), "1.0.0");
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let (host, sink) = host(catalog);
    host.set_added(
        &ws(),
        vec![PluginGrant::of(&host.found().valid[0], Timestamp(0))],
    );
    let old = host.inner.slot(&ws(), "notes").unwrap();

    let updated = install(&store, tmp.path(), "2.0.0");
    assert!(host.swap_installed(&id(), Some(updated)).await.unwrap());
    assert_eq!(version_found(&host).as_deref(), Some("2.0.0"));
    host.reloaded(&id());
    assert!(lock(&old.state).removed);
    let new = host.inner.slot(&ws(), "notes").unwrap();
    assert_eq!(new.manifest.version, "2.0.0");
    let view = last_view(&sink, "notes");
    assert_eq!(view["version"], "2.0.0");
    assert_eq!(view["origin"]["previous"], "1.0.0");

    let back = store.undo("notes", &host.found()).unwrap();
    assert!(
        host.swap_installed(&id(), Some(now(&store, back.dir)))
            .await
            .unwrap()
    );
    host.reloaded(&id());
    assert_eq!(version_found(&host).as_deref(), Some("1.0.0"));
    assert_eq!(
        host.inner.slot(&ws(), "notes").unwrap().manifest.version,
        "1.0.0"
    );
    assert_eq!(host.catalog().entries.len(), 1);
}

#[tokio::test]
async fn a_new_install_is_added_and_a_removal_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    let (host, sink) = host(Catalog::default());
    host.set_added(&ws(), Vec::new());

    let installed = install(&store, tmp.path(), "1.0.0");
    assert!(host.swap_installed(&id(), Some(installed)).await.unwrap());
    host.reloaded(&id());
    assert_eq!(version_found(&host).as_deref(), Some("1.0.0"));
    assert_eq!(last_view(&sink, "notes")["version"], "1.0.0");

    store.remove("notes", Vec::new()).unwrap();
    assert!(host.swap_installed(&id(), None).await.unwrap());
    host.reloaded(&id());
    assert_eq!(version_found(&host), None);
    assert_eq!(last_view(&sink, "notes"), Value::Null);
}

/// Where a lesson may edit a plugin's agent file in place: its source, never Papote's copy.
#[tokio::test]
async fn only_a_plugin_read_from_a_local_folder_has_a_source_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    install(&store, tmp.path(), "1.0.0");
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let (installed, _sink) = host(catalog);
    assert_eq!(
        installed.source_folder("notes"),
        None,
        "an update replaces it"
    );
    assert_eq!(installed.source_folder("nobody"), None);

    // The same id from a local folder, hiding the installed one: read in place.
    let local = tmp.path().join("local");
    write(&local.join("notes"), "9.0.0-dev");
    let (catalog, _) = Catalog::load_with(std::slice::from_ref(&local), Some(&store), &mut |_| {});
    let (host, _sink) = host(catalog);
    assert_eq!(host.source_folder("notes"), Some(local.join("notes")));
}

#[tokio::test]
async fn a_local_plugin_of_the_id_keeps_running_and_says_what_it_shadows() {
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    let local = tmp.path().join("local");
    write(&local.join("notes"), "9.0.0-dev");
    let (catalog, _) = Catalog::load_with(&[local], Some(&store), &mut |_| {});
    let (host, _sink) = host(catalog);

    let installed = install(&store, tmp.path(), "1.0.0");
    assert!(!host.swap_installed(&id(), Some(installed)).await.unwrap());
    assert_eq!(version_found(&host).as_deref(), Some("9.0.0-dev"));
    let catalog = host.catalog();
    let PluginOrigin::Local { shadows: Some(s) } = &catalog.entries[0].origin else {
        panic!("{:?}", catalog.entries[0].origin);
    };
    assert_eq!(s.version, "1.0.0");
    assert_eq!(catalog.entries.len(), 1);

    assert!(!host.swap_installed(&id(), None).await.unwrap());
    let catalog = host.catalog();
    assert!(matches!(
        catalog.entries[0].origin,
        PluginOrigin::Local { shadows: None }
    ));
}
