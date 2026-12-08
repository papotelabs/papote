//! `sources.json` on disk: the default, the atomic write, a bad file set aside, removal of a
//! source and its state folder, the sweep at load, and the installer's sweep sparing the file.

use super::*;
use papote_core::plugin::sources::{CATALOGUE_ID, SourceChannel, SourceKind};
use papote_core::plugin::sources_edit::SourceChange;
use serde_json::json;

fn acme() -> serde_json::Value {
    json!({ "id": "acme", "kind": "company-copy", "name": "Acme internal",
            "address": "https://plugins.acme.example/papote", "rootFingerprint": "4f9a 33c1",
            "badge": "Acme" })
}

fn write_file(store: &SourcesStore, value: &serde_json::Value) {
    std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    std::fs::write(store.path(), value.to_string()).unwrap();
}

#[test]
fn a_missing_file_is_the_catalogue_alone_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    let read = store.load();
    assert_eq!(read.file, SourcesFile::default());
    assert!(read.warnings.is_empty());
    assert!(!store.path().exists());
}

#[test]
fn a_change_is_written_whole_and_read_back() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    write_file(&store, &json!({ "version": 1, "sources": [acme()] }));
    let change = SourceChange {
        channel: Some(SourceChannel::Beta),
        ..SourceChange::default()
    };
    store.change(|f| f.update("acme", change)).unwrap();
    let again = SourcesStore::new(tmp.path()).read();
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.file.order().len(), 2, "the catalogue was added");
    assert_eq!(again.file.get("acme").unwrap().channel, SourceChannel::Beta);
    assert!(!store.path().with_extension("json.tmp").exists());
    let text: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(store.path()).unwrap()).unwrap();
    assert_eq!(text["version"], 1);
    assert_eq!(text["updates"]["policy"], "ask");
    assert_eq!(text["sources"][1]["kind"], "papote-catalogue");
    assert!(text["sources"][1].get("address").is_none());
}

#[test]
fn a_refused_change_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    let refused = store.change(|f| f.remove(CATALOGUE_ID));
    assert!(matches!(
        refused,
        Err(SourcesError::Refused(SourceRefusal::BuiltIn { .. }))
    ));
    assert!(!store.path().exists());
}

#[test]
fn an_unreadable_file_is_set_aside_and_the_default_used_without_sweeping() {
    for bad in [
        "{ not json".to_owned(),
        json!({ "version": 1, "sources": [acme(), acme()] }).to_string(),
        json!({ "version": 9, "sources": [] }).to_string(),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let store = SourcesStore::new(tmp.path());
        std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        std::fs::write(store.path(), &bad).unwrap();
        let state = store.state_dir(&SourceId::parse("acme").unwrap());
        std::fs::create_dir_all(&state).unwrap();
        let read = store.load();
        assert_eq!(read.file, SourcesFile::default(), "{bad}");
        assert!(
            read.warnings[0].contains(SOURCES_BAD),
            "{:?}",
            read.warnings
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("plugins").join(SOURCES_BAD)).unwrap(),
            bad
        );
        assert!(!store.path().exists());
        assert!(state.exists(), "a repair deletes no state");
    }
}

#[test]
fn removing_a_source_deletes_its_state_folder_and_load_sweeps_orphans() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    write_file(&store, &json!({ "version": 1, "sources": [acme()] }));
    let acme_state = store.state_dir(&SourceId::parse("acme").unwrap());
    std::fs::create_dir_all(acme_state.join("tuf-state")).unwrap();
    std::fs::write(acme_state.join("root.json"), "{}").unwrap();
    let catalogue_state = store.state_dir(&SourceId::catalogue());
    std::fs::create_dir_all(&catalogue_state).unwrap();
    let orphan = tmp.path().join(SOURCES_STATE_FOLDER).join("gone");
    std::fs::create_dir_all(&orphan).unwrap();

    let read = store.load();
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
    assert!(!orphan.exists() && acme_state.exists() && catalogue_state.exists());

    let (removed, _) = store.remove("acme").unwrap();
    assert_eq!(removed.kind, SourceKind::CompanyCopy);
    assert!(!acme_state.exists());
    assert_eq!(store.read().file.order(), [SourceId::catalogue()]);
    assert!(matches!(
        store.remove("acme"),
        Err(SourcesError::Refused(SourceRefusal::UnknownSource { .. }))
    ));
}

#[test]
fn the_installers_sweep_leaves_the_sources_file() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    write_file(&store, &json!({ "version": 1, "sources": [acme()] }));
    crate::InstalledStore::new(tmp.path()).load();
    assert!(store.read().file.get("acme").is_some());
}

fn globex() -> papote_core::plugin::sources_edit::NewSource {
    papote_core::plugin::sources_edit::NewSource {
        kind: SourceKind::CompanyCopy,
        name: "Globex".into(),
        address: "https://plugins.globex.example".into(),
        root_fingerprint: Some("9d42 e1b7".into()),
        channel: SourceChannel::Stable,
        badge: None,
        confirm_badge: false,
        root_badge: None,
    }
}

#[test]
fn adding_a_source_keeps_its_root_over_a_leftover_folder_and_writes_the_file() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    let leftover = store.state_dir(&SourceId::parse("globex").unwrap());
    std::fs::create_dir_all(leftover.join("tuf-state")).unwrap();

    let (id, read) = store.add(globex(), Some(b"{\"root\":1}")).unwrap();
    assert_eq!(id.as_str(), "globex");
    assert_eq!(read.file.order().last(), Some(&id));
    assert_eq!(
        std::fs::read(store.state_dir(&id).join(ROOT_FILE)).unwrap(),
        b"{\"root\":1}"
    );
    assert!(
        !leftover.join("tuf-state").exists(),
        "a removed source's state is not reused"
    );
    let again = SourcesStore::new(tmp.path()).read().file;
    assert!(again.get("globex").is_some());
}

#[test]
fn a_refused_add_writes_neither_the_file_nor_a_root() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    let badged = papote_core::plugin::sources_edit::NewSource {
        badge: Some("Globex".into()),
        ..globex()
    };
    assert!(matches!(
        store.add(badged, Some(b"{}")),
        Err(SourcesError::Refused(
            SourceRefusal::BadgeNeedsConfirmation { .. }
        ))
    ));
    assert!(!store.path().exists());
    assert!(!tmp.path().join(SOURCES_STATE_FOLDER).exists());
}

#[test]
fn a_file_that_cannot_be_read_now_is_left_alone_and_no_change_writes_over_it() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    // A folder in its place: reading fails with an error other than "not found", as a file
    // locked by an antivirus scan does on Windows.
    std::fs::create_dir_all(store.path()).unwrap();
    std::fs::write(store.path().join("keep"), "k").unwrap();
    let read = store.read();
    assert_eq!(read.file, SourcesFile::default());
    assert!(read.warnings[0].contains("cannot be read now"), "{read:?}");
    let loaded = store.load();
    assert_eq!(loaded.warnings.len(), 1);
    assert!(
        store.change(|file| file.remove("papote")).is_err(),
        "a change is refused"
    );
    assert!(store.add(globex(), None).is_err());
    assert!(store.path().join("keep").exists(), "nothing was set aside");
    assert!(!tmp.path().join("plugins").join(SOURCES_BAD).exists());
}

#[test]
fn a_second_bad_file_does_not_replace_the_first_set_aside() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SourcesStore::new(tmp.path());
    std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    for bad in ["{ one", "{ two"] {
        std::fs::write(store.path(), bad).unwrap();
        store.read();
    }
    let plugins = tmp.path().join("plugins");
    assert_eq!(
        std::fs::read_to_string(plugins.join(SOURCES_BAD)).unwrap(),
        "{ one"
    );
    let second = plugins.join(format!("{SOURCES_BAD}.2"));
    assert_eq!(std::fs::read_to_string(second).unwrap(), "{ two");
}
