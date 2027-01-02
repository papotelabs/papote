//! What the plugins kept on disk for a workspace (`PluginHost::forget_workspace_files`): forgotten
//! when it is deleted, and at a creation of its slug, so a new workspace of the same name never
//! finds a deleted one's Terminal tabs or Runner approvals.

use super::world;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::store::Store;
use crate::view::Topic;

#[test]
fn delete_forgets_the_workspaces_plugin_files() {
    let w = world();
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    assert_eq!(w.plugins.forgotten_files(), vec![w.slug.clone()]);
}

#[test]
fn delete_is_done_even_when_the_plugin_files_stay() {
    let w = world();
    w.plugins.fail_forgetting_files(true);
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    assert_eq!(block_on(w.store.workspace(&w.slug)).unwrap(), None);
}

#[test]
fn create_forgets_what_a_deleted_workspace_of_the_slug_left() {
    let w = world();
    let name = block_on(w.store.workspace(&w.slug)).unwrap().unwrap().name;
    w.plugins.fail_forgetting_files(true);
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    w.plugins.fail_forgetting_files(false);

    let again = block_on(w.engine.create_workspace(&name, None)).unwrap();
    assert_eq!(again.slug, w.slug, "the same slug, free again");
    assert_eq!(w.plugins.forgotten_files(), vec![w.slug.clone()]);
}

#[test]
fn a_creation_waits_for_a_deletion_of_its_slug_to_finish() {
    use futures_util::FutureExt;
    let w = world();
    let name = block_on(w.store.workspace(&w.slug)).unwrap().unwrap().name;
    // A deletion in its middle: it holds the slug, its record is gone, and its plugin files and
    // its `null` are still to come.
    let deleting = block_on(w.engine.edit_workspace(&w.slug));
    block_on(w.store.delete_workspace(&w.slug, crate::time::Timestamp(1))).unwrap();
    let mut create = Box::pin(w.engine.create_workspace(&name, None));
    assert!(
        (&mut create).now_or_never().is_none(),
        "the creation waits for the deletion"
    );
    assert!(
        w.plugins.forgotten_files().is_empty(),
        "nothing of the slug touched yet"
    );
    drop(deleting);
    let made = block_on(create).unwrap();
    assert_eq!(made.slug, w.slug);
    assert_eq!(w.plugins.forgotten_files(), vec![w.slug.clone()]);
}

#[test]
fn create_is_refused_when_the_leftover_plugin_files_stay() {
    let w = world();
    w.plugins.fail_forgetting_files(true);
    let err = block_on(w.engine.create_workspace("Fresh", None)).unwrap_err();
    assert!(
        matches!(&err, EngineError::Conflict(m) if m.contains("plugin files")),
        "{err:?}"
    );
    let all = block_on(w.store.workspaces()).unwrap();
    assert!(all.iter().all(|ws| ws.slug.as_str() != "fresh"), "not kept");
    let published = w
        .sink
        .ops()
        .into_iter()
        .any(|(t, _)| t == Topic::Workspaces);
    assert!(!published, "never published");
}
