//! A saved local folder put in the catalogue and taken out without a restart: its plugin folders
//! are read in place, a folder may be one plugin's own, a valid one hides an installed plugin of
//! its id (and that one is named to be put back when the folder goes), a refused one is listed.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::host::Host;
use crate::installed::{Candidate, InstalledStore};
use papote_core::fakes::RecordingSink;
use papote_core::plugin::PluginHost;
use papote_core::plugin::install::{InstallOrigin, PluginOrigin};
use papote_core::plugin::install_plan::InstallScope;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

fn write(dir: &Path, id: &str, version: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let m = json!({ "id": id, "name": id, "version": version, "api": 1 });
    std::fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
}

fn host(catalog: Catalog) -> Host {
    Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test")
}

fn ids(host: &Host) -> Vec<String> {
    let mut ids: Vec<String> = host
        .found()
        .valid
        .iter()
        .map(|m| m.id.to_string())
        .collect();
    ids.sort();
    ids
}

fn id(s: &str) -> PluginId {
    PluginId::parse(s).unwrap()
}

#[tokio::test]
async fn a_folder_of_plugins_and_a_plugins_own_folder_come_and_go() {
    let tmp = tempfile::tempdir().unwrap();
    let many = tmp.path().join("many");
    write(&many.join("a"), "alpha", "1.0.0");
    write(&many.join("b"), "beta", "1.0.0");
    let one = tmp.path().join("one");
    write(&one, "gamma", "1.0.0");
    let host = host(Catalog::default());

    let sync = host.sync_local_folder(&many, true).await.unwrap();
    assert_eq!(sync.changed, [id("alpha"), id("beta")]);
    let sync = host.sync_local_folder(&one, true).await.unwrap();
    assert_eq!(sync.changed, [id("gamma")]);
    assert_eq!(ids(&host), ["alpha", "beta", "gamma"]);
    // A second time reads the ones there again (a Reload) and adds what is new in the folder.
    write(&many.join("a"), "alpha", "1.1.0");
    write(&many.join("c"), "delta", "1.0.0");
    let again = host.sync_local_folder(&many, true).await.unwrap();
    assert_eq!(again.changed, [id("delta"), id("alpha"), id("beta")]);
    assert!(again.refused.is_empty(), "{again:?}");
    let alpha = host.found().get("alpha").map(|m| m.version.clone());
    assert_eq!(alpha.as_deref(), Some("1.1.0"));
    assert_eq!(ids(&host), ["alpha", "beta", "delta", "gamma"]);

    let sync = host.sync_local_folder(&many, false).await.unwrap();
    assert_eq!(sync.changed, [id("alpha"), id("beta"), id("delta")]);
    assert_eq!(ids(&host), ["gamma"]);
    // Its plugins are local ones: a plugin of the same id elsewhere is not touched.
    let sync = host
        .sync_local_folder(&tmp.path().join("nothing"), false)
        .await
        .unwrap();
    assert_eq!(sync, Default::default());
}

#[tokio::test]
async fn a_second_plugin_of_an_id_and_a_manifest_that_does_not_read_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("f");
    write(&folder.join("a"), "alpha", "1.0.0");
    write(&folder.join("copy"), "alpha", "2.0.0");
    std::fs::create_dir_all(folder.join("bad")).unwrap();
    std::fs::write(folder.join("bad/plugin.json"), "{ not json").unwrap();
    let host = host(Catalog::default());

    let sync = host.sync_local_folder(&folder, true).await.unwrap();
    assert_eq!(sync.changed, [id("alpha")]);
    assert_eq!(sync.refused.len(), 2, "{sync:?}");
    assert_eq!(host.found().valid.len(), 1);
    assert_eq!(host.found().refused.len(), 2);
}

#[tokio::test]
async fn a_local_plugin_cannot_take_the_id_of_an_installed_one() {
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    let unpacked = tmp.path().join("unpacked");
    write(&unpacked, "notes", "1.0.0");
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
    store
        .apply(&candidate, &plan, &scope, Timestamp(1))
        .unwrap();
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let host = host(catalog);
    assert!(matches!(
        host.catalog().entries[0].origin,
        PluginOrigin::Installed { .. }
    ));

    let dev = tmp.path().join("dev");
    write(&dev.join("notes"), "notes", "9.0.0");
    let sync = host.sync_local_folder(&dev, true).await.unwrap();
    // The id is not put in force by the local folder, and the refusal names it.
    assert!(sync.changed.is_empty(), "{:?}", sync.changed);
    assert_eq!(sync.refused.len(), 1, "{:?}", sync.refused);
    assert!(
        sync.refused[0].contains("\"notes\"") && sync.refused[0].contains("installed"),
        "{}",
        sync.refused[0]
    );
    // The installed plugin stays, and its version is the installed one's.
    let entries = host.catalog().entries.clone();
    let installed: Vec<_> = entries
        .iter()
        .filter(|e| matches!(&e.manifest, Ok(m) if m.id == id("notes")))
        .collect();
    assert_eq!(installed.len(), 1);
    assert!(matches!(
        installed[0].origin,
        PluginOrigin::Installed { .. }
    ));
    assert_eq!(installed[0].manifest.as_ref().unwrap().version, "1.0.0");

    // Taking the folder out leaves the installed plugin alone.
    let sync = host.sync_local_folder(&dev, false).await.unwrap();
    assert!(sync.unshadow.is_empty());
    assert!(matches!(
        host.catalog().entries[0].origin,
        PluginOrigin::Installed { .. }
    ));
}

#[tokio::test]
async fn a_plugin_another_saved_folder_still_lists_stays_when_one_goes() {
    let tmp = tempfile::tempdir().unwrap();
    let outer = tmp.path().join("p");
    write(&outer.join("a"), "alpha", "1.0.0");
    let inner = outer.join("x");
    write(&inner, "xray", "1.0.0");
    let host = host(Catalog::default());
    host.sync_local_folder(&outer, true).await.unwrap();
    host.sync_local_folder(&inner, true).await.unwrap();
    assert_eq!(ids(&host), ["alpha", "xray"]);

    let sync = host.sync_local_folder(&outer, false).await.unwrap();
    assert_eq!(sync.changed, [id("alpha")]);
    assert_eq!(
        ids(&host),
        ["xray"],
        "the inner saved folder still lists it"
    );
    host.sync_local_folder(&inner, false).await.unwrap();
    assert!(ids(&host).is_empty());

    // The same at start: one entry, kept by both sources.
    let (catalog, warnings) = Catalog::load(&[outer.clone(), inner.clone()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = self::host(catalog);
    assert_eq!(ids(&host), ["alpha", "xray"]);
    assert!(
        host.found().refused.is_empty(),
        "{:?}",
        host.found().refused
    );
    host.sync_local_folder(&inner, false).await.unwrap();
    assert_eq!(
        ids(&host),
        ["alpha", "xray"],
        "the outer folder still lists it"
    );
}

#[cfg(windows)]
#[tokio::test]
async fn a_folder_taken_out_under_another_case_is_the_same_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("Plugins");
    write(&folder.join("a"), "alpha", "1.0.0");
    let host = host(Catalog::default());
    host.sync_local_folder(&folder, true).await.unwrap();
    let other_case = std::path::PathBuf::from(folder.to_string_lossy().to_uppercase());
    let sync = host.sync_local_folder(&other_case, false).await.unwrap();
    assert_eq!(sync.changed, [id("alpha")]);
    assert!(ids(&host).is_empty());
}
