//! `workspace.delete` with `deleteFolder`: the folder moved to the trash through the server's
//! [`crate::create_workspace::WorkspaceFolders`], after every refusal and after the plugins
//! stop; a trash that refuses keeps the workspace whole.

use super::{World, world};
use crate::conversation::ConversationState;
use crate::create_workspace::FolderError;
use crate::engine::EngineError;
use crate::fakes::{FakeWorkspaceFolders, block_on};
use crate::plugin::PluginHost;
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use std::collections::BTreeMap;
use std::sync::Arc;

const FOLDER: &str = "/home/me/Papote/dev";

fn grant() -> PluginGrant {
    PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions: Default::default(),
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    }
}

/// A world whose workspace has `folder` and the plugin `demo`, its engine wired to `folders`.
fn folder_world(folder: Option<&str>, folders: &Arc<FakeWorkspaceFolders>) -> World {
    let w = world();
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = folder.map(str::to_owned);
    let set = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(w.store.commit(set)).unwrap();
    block_on(w.store.set_added_plugins(&w.slug, vec![grant()])).unwrap();
    let engine = w.restarted().with_workspace_folders(folders.clone());
    w.plugins.set_added(&w.slug, vec![grant()]);
    World { engine, ..w }
}

fn gone(w: &World) -> bool {
    block_on(w.store.workspace(&w.slug)).unwrap().is_none()
}

#[test]
fn by_default_the_folder_is_left() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let w = folder_world(Some(FOLDER), &folders);
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    assert!(gone(&w));
    assert!(folders.trashed().is_empty());
}

#[test]
fn asked_the_folder_goes_to_the_trash_and_the_workspace_is_deleted() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let w = folder_world(Some(FOLDER), &folders);
    block_on(w.engine.delete_workspace(&w.slug, true)).unwrap();
    assert_eq!(folders.trashed(), vec![FOLDER.to_owned()]);
    assert!(gone(&w));
    assert!(w.plugins.added(&w.slug).is_empty(), "its plugins stop");
    assert_eq!(w.conversation().workspace, None);
}

#[test]
fn a_trash_that_refuses_keeps_the_workspace_and_its_plugins() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    *folders.refuse.lock().unwrap() = Some(FolderError::Failed("no trash on this drive".into()));
    let w = folder_world(Some(FOLDER), &folders);
    let err = block_on(w.engine.delete_workspace(&w.slug, true)).unwrap_err();
    assert_eq!(
        err,
        EngineError::FolderNotTrashed {
            workspace: w.slug.clone(),
            message: "no trash on this drive".into(),
        }
    );
    assert!(!gone(&w));
    assert_eq!(w.conversation().workspace, Some(w.slug.clone()));
    assert_eq!(
        block_on(w.store.added_plugins(&w.slug)).unwrap(),
        vec![grant()]
    );
    assert_eq!(w.plugins.added(&w.slug), vec![grant()], "added back");
    // Nothing held: deleting without the folder goes through.
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    assert!(gone(&w));
}

#[test]
fn a_workspace_without_a_folder_is_deleted_without_asking_the_trash() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    *folders.refuse.lock().unwrap() = Some(FolderError::Failed("not asked".into()));
    let w = folder_world(None, &folders);
    block_on(w.engine.delete_workspace(&w.slug, true)).unwrap();
    assert!(gone(&w));
}

#[test]
fn a_running_turn_refuses_before_the_folder_is_touched() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let w = folder_world(Some(FOLDER), &folders);
    w.provider.push_text("Hello.");
    block_on(w.engine.send(&w.conv, "Hi")).unwrap();
    assert_eq!(w.conversation().state, ConversationState::Working);
    let err = block_on(w.engine.delete_workspace(&w.slug, true)).unwrap_err();
    assert!(matches!(err, EngineError::WorkspaceRunning { .. }));
    assert!(folders.trashed().is_empty());
    assert_eq!(w.plugins.added(&w.slug), vec![grant()], "still running");
}

#[test]
fn a_plugin_change_under_way_refuses_before_the_folder_is_touched() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let w = folder_world(Some(FOLDER), &folders);
    let _changing = w.engine.gateway.hold_for_deletion(&w.slug).unwrap();
    let err = block_on(w.engine.delete_workspace(&w.slug, true)).unwrap_err();
    assert_eq!(err, EngineError::Busy);
    assert!(folders.trashed().is_empty());
    assert!(!gone(&w));
}

#[test]
fn an_unknown_workspace_is_not_found_and_nothing_is_trashed() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let w = folder_world(Some(FOLDER), &folders);
    let other = crate::ids::WorkspaceSlug::parse("nope").unwrap();
    let err = block_on(w.engine.delete_workspace(&other, true)).unwrap_err();
    assert!(matches!(err, EngineError::NotFound { .. }));
    assert!(folders.trashed().is_empty());
}

#[test]
fn a_store_failure_after_the_trash_adds_the_plugins_back() {
    let folders = Arc::new(FakeWorkspaceFolders::default());
    let w = folder_world(Some(FOLDER), &folders);
    w.store.fail_workspace_deletes(true);
    let err = block_on(w.engine.delete_workspace(&w.slug, true)).unwrap_err();
    assert!(matches!(err, EngineError::Store(_)), "{err:?}");
    assert_eq!(folders.trashed(), vec![FOLDER.to_owned()]);
    assert!(!gone(&w), "still recorded");
    assert_eq!(w.plugins.added(&w.slug), vec![grant()], "added back");
    // Nothing held: once the store deletes again, it goes.
    w.store.fail_workspace_deletes(false);
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    assert!(gone(&w));
}
