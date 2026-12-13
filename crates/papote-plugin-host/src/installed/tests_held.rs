//! An `installed.json` that exists but cannot be read now (another program holds it), and
//! corrupt ones set aside one after another: the original record is never lost.

use super::tests::store_with;
#[cfg(windows)]
use super::tests::write_plugin;
use super::*;
#[cfg(windows)]
use papote_core::plugin::install::InstallOrigin;
use std::fs;

#[test]
fn every_corrupt_record_is_kept_aside_none_replaces_another() {
    let (_tmp, store) = store_with(&["1.0.0"]);
    let index_path = store.root().join(INDEX_FILE);
    fs::write(&index_path, "{ first").unwrap();
    assert!(store.load().warnings[0].contains(INDEX_BAD));
    fs::write(&index_path, "{ second").unwrap();
    let loaded = store.load();
    assert!(
        loaded.warnings[0].contains("installed.json.bad.2"),
        "{:?}",
        loaded.warnings
    );
    assert_eq!(
        fs::read_to_string(store.root().join(INDEX_BAD)).unwrap(),
        "{ first"
    );
    assert_eq!(
        fs::read_to_string(store.root().join("installed.json.bad.2")).unwrap(),
        "{ second"
    );
    assert_eq!(loaded.index.get("demo").unwrap().active, "1.0.0");
}

/// Opens `path` as another program would hold it: no other handle may read, write or rename it.
#[cfg(windows)]
fn hold_exclusively(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt as _;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

#[cfg(windows)]
#[test]
fn a_record_held_for_a_moment_is_read_once_it_is_free() {
    let (_tmp, store) = store_with(&["1.1.0", "1.0.0"]);
    let held = hold_exclusively(&store.root().join(INDEX_FILE));
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        drop(held);
    });
    let loaded = store.load();
    release.join().unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let demo = loaded.index.get("demo").unwrap();
    assert!(matches!(
        demo.active_version().unwrap().origin,
        InstallOrigin::File { .. }
    ));
}

#[cfg(windows)]
#[test]
fn a_record_held_throughout_is_neither_rewritten_nor_swept_and_changes_refuse() {
    let (_tmp, store) = store_with(&["1.1.0", "1.0.0"]);
    // A version the record does not keep: a sweep with a rebuilt record would remove it.
    write_plugin(
        &store.version_dir("demo", "0.9.0").unwrap(),
        "demo",
        "0.9.0",
    );
    let index_path = store.root().join(INDEX_FILE);
    let before = fs::read(&index_path).unwrap();
    let held = hold_exclusively(&index_path);

    let loaded = store.load();
    assert!(
        loaded.warnings[0].contains("cannot be read now"),
        "{:?}",
        loaded.warnings
    );
    // The plugins still load for this run, from the folders.
    assert_eq!(loaded.index.get("demo").unwrap().active, "1.1.0");
    assert!(store.version_dir("demo", "0.9.0").unwrap().is_dir());
    assert!(store.record("demo").is_some());
    let refused = store.remove("demo", Vec::new()).unwrap_err();
    assert!(
        refused.to_string().contains("nothing was changed"),
        "{refused}"
    );

    drop(held);
    assert_eq!(
        fs::read(&index_path).unwrap(),
        before,
        "the record is whole"
    );
    assert!(!store.root().join(INDEX_BAD).exists());
    let loaded = store.load();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert!(matches!(
        loaded
            .index
            .get("demo")
            .unwrap()
            .active_version()
            .unwrap()
            .origin,
        InstallOrigin::File { .. }
    ));
}

#[cfg(windows)]
#[test]
fn a_corrupt_record_that_cannot_be_set_aside_is_not_written_over() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let (_tmp, store) = store_with(&["1.0.0"]);
    let index_path = store.root().join(INDEX_FILE);
    fs::write(&index_path, "{ cut").unwrap();
    // Readable by others, but neither renamed nor replaced while this handle is open.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&index_path)
        .unwrap();
    let loaded = store.load();
    assert!(
        loaded
            .warnings
            .iter()
            .any(|w| w.contains("cannot set aside")),
        "{:?}",
        loaded.warnings
    );
    assert_eq!(loaded.index.get("demo").unwrap().active, "1.0.0");
    drop(held);
    assert_eq!(fs::read_to_string(&index_path).unwrap(), "{ cut");
}

#[cfg(unix)]
#[test]
fn a_record_that_may_not_be_read_is_left_as_it_is() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_tmp, store) = store_with(&["1.0.0"]);
    let index_path = store.root().join(INDEX_FILE);
    let before = fs::read(&index_path).unwrap();
    fs::set_permissions(&index_path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&index_path).is_ok() {
        return; // Run as root: permissions are not enforced.
    }
    let loaded = store.load();
    assert!(loaded.warnings[0].contains("cannot be read now"));
    assert!(store.remove("demo", Vec::new()).is_err());
    fs::set_permissions(&index_path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(fs::read(&index_path).unwrap(), before);
    assert!(!store.root().join(INDEX_BAD).exists());
}
