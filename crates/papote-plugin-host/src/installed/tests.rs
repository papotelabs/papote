//! Reading the installed store: a missing, corrupted or half-written `installed.json`, the
//! sweep, and the catalogue loading installed plugins beside local ones (shadowing).

use super::*;
use crate::catalog::{Catalog, Loading};
use papote_core::plugin::grant_place::{GrantPlace, GrantedPlaces};
use papote_core::plugin::install::{InstallOrigin, PluginOrigin, ShadowedInstall};
use serde_json::json;
use std::fs;

/// Writes a plugin folder `dir` holding a minimal `plugin.json` of `id` `version`, plus a file.
pub(super) fn write_plugin(dir: &Path, id: &str, version: &str) {
    fs::create_dir_all(dir.join("views")).unwrap();
    let manifest = json!({ "id": id, "name": id.to_uppercase(), "version": version, "api": 1 });
    fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("views/readme.txt"), format!("{id} {version}")).unwrap();
}

fn file_origin() -> InstallOrigin {
    InstallOrigin::File {
        path: "C:/plugins/demo.zip".into(),
    }
}

/// A store under a new temporary folder holding `demo` at `versions` (the first active, the
/// second kept), recorded as from a file.
pub(super) fn store_with(versions: &[&str]) -> (tempfile::TempDir, InstalledStore) {
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(tmp.path());
    let mut plugin = InstalledPlugin {
        active: versions[0].into(),
        previous: versions.get(1).map(|v| (*v).to_owned()),
        versions: Default::default(),
    };
    for v in versions {
        write_plugin(&store.version_dir("demo", v).unwrap(), "demo", v);
        plugin.versions.insert(
            (*v).to_owned(),
            InstalledVersion {
                origin: file_origin(),
                checksum: "ab".into(),
                installed_at: Timestamp(5),
            },
        );
    }
    let mut index = InstalledIndex::default();
    index
        .plugins
        .insert(PluginId::parse("demo").unwrap(), plugin);
    store.write_index(&index).unwrap();
    (tmp, store)
}

#[test]
fn an_empty_folder_has_nothing_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let loaded = InstalledStore::new(tmp.path()).load();
    assert_eq!(loaded, Loaded::default());
    assert!(
        !tmp.path().join(INSTALLED_FOLDER).exists(),
        "reading writes nothing"
    );
}

#[test]
fn the_record_reads_back() {
    let (_tmp, store) = store_with(&["1.1.0", "1.0.0"]);
    let loaded = store.load();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let demo = loaded.index.get("demo").unwrap();
    assert_eq!(demo.active, "1.1.0");
    assert_eq!(demo.previous.as_deref(), Some("1.0.0"));
    assert!(!store.root().join(INDEX_TMP).exists());
}

#[test]
fn a_corrupted_record_is_set_aside_and_rebuilt_from_the_folders() {
    let (_tmp, store) = store_with(&["1.1.0", "1.0.0"]);
    // A third, older version and a folder that is no version.
    write_plugin(
        &store.version_dir("demo", "0.9.0").unwrap(),
        "demo",
        "0.9.0",
    );
    fs::create_dir_all(store.root().join("demo/notes")).unwrap();
    let index_path = store.root().join(INDEX_FILE);
    let text = fs::read_to_string(&index_path).unwrap();
    // Cut in the middle, as a disk failure might leave it.
    fs::write(&index_path, &text[..text.len() / 2]).unwrap();

    let loaded = store.load();
    assert!(
        loaded.warnings[0].contains("could not be read"),
        "{:?}",
        loaded.warnings
    );
    let demo = loaded.index.get("demo").unwrap();
    assert_eq!(demo.active, "1.1.0", "the highest version runs");
    assert_eq!(demo.previous.as_deref(), Some("1.0.0"));
    assert_eq!(demo.versions.len(), 2);
    let v = demo.active_version().unwrap();
    assert_eq!(v.origin, InstallOrigin::Recovered);
    assert_eq!(
        v.checksum,
        tree::tree_sha256(&store.version_dir("demo", "1.1.0").unwrap()).unwrap()
    );
    assert_eq!(
        fs::read_to_string(store.root().join(INDEX_BAD)).unwrap(),
        &text[..text.len() / 2]
    );
    // The rebuilt record is written, and what it leaves out swept.
    assert_eq!(store.load().index, loaded.index);
    assert!(!store.version_dir("demo", "0.9.0").unwrap().exists());
    assert!(!store.root().join("demo/notes").exists());
}

#[test]
fn a_record_breaking_its_invariants_is_rebuilt_too() {
    let (_tmp, store) = store_with(&["1.0.0"]);
    let bad = json!({ "format": 1, "plugins": { "demo": { "active": "2.0.0", "previous": null, "versions": {} } } });
    fs::write(store.root().join(INDEX_FILE), bad.to_string()).unwrap();
    let loaded = store.load();
    assert!(loaded.warnings[0].contains("active version 2.0.0 has no entry"));
    assert_eq!(loaded.index.get("demo").unwrap().active, "1.0.0");
}

#[test]
fn a_missing_record_beside_version_folders_is_rebuilt_not_swept() {
    let (_tmp, store) = store_with(&["1.0.0"]);
    fs::remove_file(store.root().join(INDEX_FILE)).unwrap();
    let loaded = store.load();
    assert!(loaded.warnings[0].contains("it is missing"));
    assert_eq!(loaded.index.get("demo").unwrap().active, "1.0.0");
    assert!(
        store
            .version_dir("demo", "1.0.0")
            .unwrap()
            .join("plugin.json")
            .is_file()
    );
}

#[test]
fn a_half_written_temporary_record_is_ignored_and_swept() {
    let (_tmp, store) = store_with(&["1.0.0"]);
    fs::write(store.root().join(INDEX_TMP), "{\"format\":1,\"plug").unwrap();
    let loaded = store.load();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(loaded.index.get("demo").unwrap().active, "1.0.0");
    assert!(!store.root().join(INDEX_TMP).exists());
}

#[test]
fn leftovers_the_record_does_not_name_are_swept() {
    let (_tmp, store) = store_with(&["1.0.0"]);
    write_plugin(
        &store.version_dir("other", "1.0.0").unwrap(),
        "other",
        "1.0.0",
    );
    write_plugin(
        &store.version_dir("demo", "0.5.0").unwrap(),
        "demo",
        "0.5.0",
    );
    write_plugin(&store.root().join(".staging/1-0"), "demo", "2.0.0");
    write_plugin(&store.root().join(".trash/1-1"), "demo", "1.0.0");
    let loaded = store.load();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert!(!store.root().join("other").exists());
    assert!(!store.version_dir("demo", "0.5.0").unwrap().exists());
    assert!(!store.root().join(".staging").exists());
    assert!(!store.root().join(".trash").exists());
    assert!(store.version_dir("demo", "1.0.0").unwrap().is_dir());
}

#[test]
fn the_catalogue_loads_installed_plugins_with_their_origin() {
    let (tmp, store) = store_with(&["1.1.0", "1.0.0"]);
    let local = tmp.path().join("local");
    write_plugin(&local.join("other"), "other", "3.0.0");
    let mut seen = Vec::new();
    let (catalog, warnings) = Catalog::load_with(&[local], Some(&store), &mut |l| {
        if let Loading::Read { done, total, .. } = l {
            seen.push((done, total));
        }
    });
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(seen, [(1, 2), (2, 2)]);
    let demo = catalog.get("demo").unwrap();
    assert_eq!(demo.dir, store.version_dir("demo", "1.1.0").unwrap());
    assert_eq!(demo.manifest.as_ref().unwrap().version, "1.1.0");
    assert_eq!(
        demo.origin,
        PluginOrigin::Installed {
            origin: file_origin(),
            installed_at: Timestamp(5),
            previous: Some("1.0.0".into()),
        }
    );
    assert_eq!(
        catalog.get("other").unwrap().origin,
        PluginOrigin::default()
    );
    assert_eq!(catalog.local_ids(), ["other".to_owned()].into());
}

#[test]
fn a_local_plugin_shadows_the_installed_one_of_its_id() {
    let (tmp, store) = store_with(&["1.0.0"]);
    let local = tmp.path().join("local");
    write_plugin(&local.join("demo-dev"), "demo", "1.2.0-dev");
    let mut shadowed = Vec::new();
    let (catalog, _) = Catalog::load_with(std::slice::from_ref(&local), Some(&store), &mut |l| {
        if let Loading::Shadowed {
            id,
            version,
            done,
            total,
        } = l
        {
            shadowed.push((id.to_owned(), version.to_owned(), done, total));
        }
    });
    assert_eq!(shadowed, [("demo".to_owned(), "1.0.0".to_owned(), 2, 2)]);
    assert_eq!(catalog.entries.len(), 1, "the installed one is not loaded");
    let demo = catalog.get("demo").unwrap();
    assert_eq!(
        demo.dir,
        std::path::absolute(local.join("demo-dev")).unwrap()
    );
    assert_eq!(
        demo.origin,
        PluginOrigin::Local {
            shadows: Some(ShadowedInstall {
                version: "1.0.0".into(),
                origin: file_origin(),
            })
        }
    );
}

#[test]
fn a_saved_source_does_not_take_an_installed_id_at_start_but_a_folder_given_does() {
    let (tmp, store) = store_with(&["1.0.0"]);
    let saved = tmp.path().join("saved");
    write_plugin(&saved.join("demo-copy"), "demo", "9.0.0");
    let none = GrantedPlaces::new();
    let (catalog, warnings) = Catalog::load_sources(
        &[],
        std::slice::from_ref(&saved),
        Some(&store),
        &none,
        &mut |_| {},
    );
    // No grant was given to the folder: the installed one runs under its id; the saved copy
    // is refused, naming it.
    let demo = catalog.get("demo").unwrap();
    assert!(matches!(demo.origin, PluginOrigin::Installed { .. }));
    assert_eq!(demo.manifest.as_ref().unwrap().version, "1.0.0");
    let copy = catalog.get("folder:demo-copy").unwrap();
    let why = copy.manifest.as_ref().unwrap_err();
    assert!(
        why.contains("\"demo\"") && why.contains("installed"),
        "{why}"
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    // Refused for the id the installed one holds, it never answers for that id.
    assert_eq!(copy.id(), None);
    assert!(matches!(
        catalog.place_of("demo"),
        Some(GrantPlace::Installed { .. })
    ));

    // The same folder given (the dev loop's `plugins/`, also saved) shadows the installed one.
    let (catalog, _) = Catalog::load_sources(
        std::slice::from_ref(&saved),
        std::slice::from_ref(&saved),
        Some(&store),
        &none,
        &mut |_| {},
    );
    let demo = catalog.get("demo").unwrap();
    assert!(matches!(
        demo.origin,
        PluginOrigin::Local { shadows: Some(_) }
    ));
    assert_eq!(demo.manifest.as_ref().unwrap().version, "9.0.0");
}

#[test]
fn at_start_the_copy_a_grant_was_given_to_is_loaded() {
    let (tmp, store) = store_with(&["1.0.0"]);
    let saved = tmp.path().join("saved");
    write_plugin(&saved.join("demo-copy"), "demo", "9.0.0");
    let folder = std::path::absolute(saved.join("demo-copy")).unwrap();
    let to_folder = GrantPlace::Folder {
        path: folder.to_string_lossy().into_owned(),
    };
    let to_installed = GrantPlace::Installed {
        origin: file_origin(),
    };
    let load = |places: Vec<GrantPlace>| {
        let granted = GrantedPlaces::from([("demo".to_owned(), places)]);
        let saved = std::slice::from_ref(&saved);
        Catalog::load_sources(&[], saved, Some(&store), &granted, &mut |_| {}).0
    };

    // Only the folder was granted: its copy loads, the installed one is shadowed.
    let catalog = load(vec![to_folder.clone()]);
    let demo = catalog.get("demo").unwrap();
    assert_eq!(demo.manifest.as_ref().unwrap().version, "9.0.0");
    assert!(matches!(
        demo.origin,
        PluginOrigin::Local { shadows: Some(_) }
    ));
    assert_eq!(catalog.place_of("demo"), Some(to_folder.clone()));

    // A grant given to the installed copy keeps it, as does an old grant with no place.
    for places in [vec![to_folder, to_installed.clone()], vec![]] {
        let catalog = load(places);
        let demo = catalog.get("demo").unwrap();
        assert_eq!(demo.manifest.as_ref().unwrap().version, "1.0.0");
        assert_eq!(catalog.place_of("demo"), Some(to_installed.clone()));
    }
}

#[test]
fn a_refused_local_folder_does_not_shadow() {
    let (tmp, store) = store_with(&["1.0.0"]);
    let local = tmp.path().join("local");
    fs::create_dir_all(local.join("demo")).unwrap();
    fs::write(local.join("demo/plugin.json"), "{ not json").unwrap();
    let (catalog, _) = Catalog::load_with(&[local], Some(&store), &mut |_| {});
    assert_eq!(catalog.entries.len(), 2);
    assert!(matches!(
        catalog.get("demo").unwrap().origin,
        PluginOrigin::Installed { .. }
    ));
}

#[test]
fn with_every_copy_refused_the_installed_one_is_the_place_of_the_id() {
    let (tmp, store) = store_with(&["1.0.0"]);
    // Both copies are refused for their `papote` range, each still claiming `demo`.
    let too_new = |dir: &Path, version: &str| {
        let m = json!({ "id": "demo", "name": "DEMO", "version": version, "api": 1,
            "papote": ">=99.0" });
        fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
    };
    let dir = store.version_dir("demo", "1.0.0").unwrap();
    tree::set_writable(&dir.join("plugin.json"), true).unwrap();
    too_new(&dir, "1.0.0");
    let saved = tmp.path().join("saved");
    write_plugin(&saved.join("demo-copy"), "demo", "9.0.0");
    too_new(&saved.join("demo-copy"), "9.0.0");
    let (catalog, _) = Catalog::load_sources(
        &[],
        std::slice::from_ref(&saved),
        Some(&store),
        &GrantedPlaces::new(),
        &mut |_| {},
    );
    assert!(catalog.entries.iter().all(|e| e.manifest.is_err()));
    assert_eq!(
        catalog.place_of("demo"),
        Some(GrantPlace::Installed {
            origin: file_origin()
        })
    );
}

#[test]
fn an_installed_folder_whose_manifest_says_another_plugin_is_refused() {
    let (_tmp, store) = store_with(&["1.0.0"]);
    let dir = store.version_dir("demo", "1.0.0").unwrap();
    tree::set_writable(&dir.join("plugin.json"), true).unwrap();
    write_plugin(&dir, "evil", "1.0.0");
    let (catalog, _) = Catalog::load_with(&[], Some(&store), &mut |_| {});
    let entry = &catalog.entries[0];
    assert_eq!(entry.key(), "folder:demo@1.0.0");
    assert!(
        entry
            .manifest
            .as_ref()
            .unwrap_err()
            .contains("installed as demo 1.0.0"),
        "{:?}",
        entry.manifest
    );
}

#[test]
fn a_version_must_be_one_plain_folder_name() {
    let store = InstalledStore::new(Path::new("app"));
    for bad in [
        "",
        ".",
        "..",
        "../x",
        "1.0.0/../../x",
        r"1.0.0\..\x",
        "C:evil",
        "1.0.0\n",
        "1.0.0\0",
    ] {
        assert!(store.version_dir("demo", bad).is_err(), "{bad:?}");
    }
    for bad_id in ["..", "../x", "Demo", "a/b", r"a\b", "C:"] {
        assert!(store.version_dir(bad_id, "1.0.0").is_err(), "{bad_id:?}");
    }
    for ok in ["1.0.0", "1.0.0-beta.1", "1.0.0+build.5"] {
        assert_eq!(
            store.version_dir("demo", ok).unwrap(),
            store.root().join("demo").join(ok)
        );
    }
}
