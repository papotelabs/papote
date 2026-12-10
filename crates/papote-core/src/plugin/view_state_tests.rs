//! The view state against fakes: its limits, a key's removal, and the isolation between
//! plugins and workspaces.

use super::*;
use crate::conversation::{Workspace, WorkspaceSettings};
use crate::fakes::{MemoryStore, block_on};
use crate::plugin::added::PluginGrant;
use crate::store::ChangeSet;
use serde_json::json;

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

fn grant(plugin: &str) -> PluginGrant {
    serde_json::from_value(json!({
        "plugin": plugin, "version": "1.0.0", "permissions": {}, "programPaths": {},
        "backend": "wasm", "componentSha256": "00", "addedAt": 0
    }))
    .unwrap()
}

/// `dev` and `other`, each with `files` and `git` added.
fn setup() -> ViewStateService {
    let store = Arc::new(MemoryStore::default());
    let ws = |s: &str| Workspace {
        slug: slug(s),
        name: s.into(),
        settings: WorkspaceSettings::default(),
        folder: None,
        avatar: None,
    };
    let changes = ChangeSet {
        workspaces: vec![ws("dev"), ws("other")],
        ..Default::default()
    };
    block_on(store.commit(changes)).unwrap();
    for s in ["dev", "other"] {
        block_on(store.set_added_plugins(&slug(s), vec![grant("files"), grant("git")])).unwrap();
    }
    ViewStateService::new(store, Arc::new(MemoryViewState::default()))
}

fn invalid(r: Result<(), ViewStateError>) -> String {
    match r {
        Err(ViewStateError::Invalid(why)) => why,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn a_value_is_kept_read_back_and_removed_with_null() {
    let s = setup();
    let dev = slug("dev");
    let filters = json!({ "status": ["open"], "sort": { "by": "name", "up": true } });
    block_on(s.set(&dev, "files", "list.filters", &filters)).unwrap();
    block_on(s.set(&dev, "files", "tab", &json!("tree"))).unwrap();
    let all = block_on(s.get(&dev, "files", None)).unwrap();
    assert_eq!(all["list.filters"], filters);
    assert_eq!(all["tab"], "tree");
    let some = block_on(s.get(&dev, "files", Some(&["tab".into(), "gone".into()]))).unwrap();
    assert_eq!(some.len(), 1);
    block_on(s.set(&dev, "files", "tab", &json!(null))).unwrap();
    assert!(
        !block_on(s.get(&dev, "files", None))
            .unwrap()
            .contains_key("tab")
    );
}

#[test]
fn plugins_and_workspaces_do_not_see_each_others_state() {
    let s = setup();
    block_on(s.set(&slug("dev"), "files", "tab", &json!("a"))).unwrap();
    block_on(s.set(&slug("dev"), "git", "tab", &json!("b"))).unwrap();
    block_on(s.set(&slug("other"), "files", "tab", &json!("c"))).unwrap();
    let read = |ws: &str, p: &str| block_on(s.get(&slug(ws), p, None)).unwrap()["tab"].clone();
    assert_eq!(read("dev", "files"), "a");
    assert_eq!(read("dev", "git"), "b");
    assert_eq!(read("other", "files"), "c");
    assert!(
        block_on(s.get(&slug("other"), "git", None))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_plugin_not_added_or_a_workspace_unknown_is_not_found() {
    let s = setup();
    let not_added = block_on(s.get(&slug("dev"), "docker", None)).unwrap_err();
    assert!(matches!(
        not_added,
        ViewStateError::Plugin(PluginError::NotFound {
            reason: NotFoundReason::NotAdded,
            ..
        })
    ));
    let unknown = block_on(s.set(&slug("nowhere"), "files", "k", &json!(1))).unwrap_err();
    assert!(matches!(
        unknown,
        ViewStateError::Plugin(PluginError::NotFound {
            reason: NotFoundReason::UnknownWorkspace,
            ..
        })
    ));
}

#[test]
fn keys_must_be_short_and_plain() {
    let s = setup();
    let dev = slug("dev");
    for bad in ["", "a b", "é", "a/b", &"k".repeat(MAX_KEY + 1)] {
        let why = invalid(block_on(s.set(&dev, "files", bad, &json!(1))));
        assert!(why.contains("1 to 64"), "{bad:?}: {why}");
    }
    block_on(s.set(&dev, "files", &"k".repeat(MAX_KEY), &json!(1))).unwrap();
    block_on(s.set(&dev, "files", "A.b_c-9", &json!(1))).unwrap();
    let bad_read = block_on(s.get(&dev, "files", Some(&["no way".into()])));
    assert!(matches!(bad_read, Err(ViewStateError::Invalid(_))));
}

#[test]
fn a_value_over_16_kib_is_refused() {
    let s = setup();
    let dev = slug("dev");
    // A string of n characters is n + 2 bytes of JSON.
    let fits = json!("x".repeat(MAX_VALUE - 2));
    block_on(s.set(&dev, "files", "big", &fits)).unwrap();
    let over = json!("x".repeat(MAX_VALUE - 1));
    let why = invalid(block_on(s.set(&dev, "files", "big", &over)));
    assert!(why.contains("at most 16384"), "{why}");
    // The earlier value stays.
    assert_eq!(block_on(s.get(&dev, "files", None)).unwrap()["big"], fits);
}

#[test]
fn the_keys_of_one_plugin_stop_at_200_and_a_replacement_still_fits() {
    let s = setup();
    let dev = slug("dev");
    for i in 0..MAX_KEYS {
        block_on(s.set(&dev, "files", &format!("k{i}"), &json!(i))).unwrap();
    }
    let why = invalid(block_on(s.set(&dev, "files", "one.more", &json!(1))));
    assert!(why.contains("200 keys"), "{why}");
    block_on(s.set(&dev, "files", "k0", &json!("replaced"))).unwrap();
    // Another plugin has its own count.
    block_on(s.set(&dev, "git", "one.more", &json!(1))).unwrap();
    // Removing one makes room.
    block_on(s.set(&dev, "files", "k1", &json!(null))).unwrap();
    block_on(s.set(&dev, "files", "one.more", &json!(1))).unwrap();
}

#[test]
fn the_state_of_one_plugin_stops_at_256_kib() {
    let s = setup();
    let dev = slug("dev");
    // Values of 16,384 bytes under keys of 3 (`vNN`): fifteen make 245,805 bytes, a sixteenth
    // would make 262,192, past 262,144.
    let chunk = json!("x".repeat(MAX_VALUE - 2));
    for i in 0..15 {
        block_on(s.set(&dev, "files", &format!("v{i:02}"), &chunk)).unwrap();
    }
    let why = invalid(block_on(s.set(&dev, "files", "v15", &chunk)));
    assert!(why.contains("at most 262144"), "{why}");
    // Replacing a value counts it once.
    block_on(s.set(&dev, "files", "v00", &chunk)).unwrap();
    // The other workspace is not full.
    block_on(s.set(&slug("other"), "files", "v15", &chunk)).unwrap();
}
