//! A grant runs only the copy it was given to: another folder's copy of the id gets no slot and
//! is listed failed with why; the same folder, and the dev loop's copy given at start in place
//! of an installed one, run as before.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::catalog::Catalog;
use crate::host::Host;
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::grant_place::{GrantPlace, GrantedPlaces};
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::view::PluginState;
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

fn write(dir: &Path, id: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
    std::fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
}

/// A host whose catalogue holds `dir`'s plugin, from a saved folder or one given at start,
/// with `notes` added to `default` under a grant given to `place`.
fn host_with(dir: &Path, given: bool, place: GrantPlace) -> (Host, WorkspaceSlug) {
    let (catalog, _) = if given {
        Catalog::load(&[dir.to_owned()])
    } else {
        Catalog::load_sources(
            &[],
            &[dir.to_owned()],
            None,
            &GrantedPlaces::new(),
            &mut |_| {},
        )
    };
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let m = host.found().get("notes").cloned().unwrap();
    let mut grant = PluginGrant::of(&m, Timestamp(0));
    grant.place = Some(place);
    let ws = WorkspaceSlug::parse("default").unwrap();
    host.set_added(&ws, vec![grant]);
    (host, ws)
}

fn folder(path: &Path) -> GrantPlace {
    GrantPlace::Folder {
        path: path.to_string_lossy().into_owned(),
    }
}

#[test]
fn another_folders_copy_of_the_id_is_held_back_and_listed_failed_with_why() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    write(&a, "notes");
    write(&b, "notes");
    let (host, ws) = host_with(&b, false, folder(&a));

    assert_eq!(host.place_of("notes"), Some(folder(&b)));
    match host.inner.slot(&ws, "notes") {
        Err(PluginError::Unavailable(why)) => {
            assert!(why.contains("held back"), "{why}");
            assert!(why.contains(&a.display().to_string()), "{why}");
        }
        other => panic!("not held back: {:?}", other.map(|_| ())),
    }
    let snapshot = host.snapshot_of(&ws);
    let view = snapshot.plugins["notes"].as_ref().unwrap();
    assert_eq!(view.state, PluginState::Failed);
    let error = view.error.as_deref().unwrap();
    assert!(error.contains("add it again"), "{error}");
    assert!(
        view.added.is_some(),
        "still listed as added, so it can be removed"
    );
    assert!(view.tabs.is_empty() && view.commands.is_empty());
    assert!(host.grant_now(&ws, "notes").is_none());
}

#[test]
fn the_folder_it_was_given_to_runs_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    write(&a, "notes");
    let (host, ws) = host_with(&a, false, folder(&a));

    assert!(host.inner.slot(&ws, "notes").is_ok());
    let snapshot = host.snapshot_of(&ws);
    let view = snapshot.plugins["notes"].as_ref().unwrap();
    assert_eq!(view.error, None);
    assert!(host.grant_now(&ws, "notes").is_some());
}

#[tokio::test]
async fn the_same_folder_read_again_with_changed_code_runs_as_before() {
    // A developer's Reload of their own plugin (the workspace's `.papote/plugin` included):
    // the copy found is still the folder the grant was given to.
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    write(&a, "notes");
    let (host, ws) = host_with(&a, false, folder(&a));
    let m = json!({ "id": "notes", "name": "notes", "version": "1.0.1", "api": 1 });
    std::fs::write(a.join("plugin.json"), m.to_string()).unwrap();
    let id = host.reread("notes").await.unwrap();
    host.reloaded(&id);

    assert_eq!(host.found().get("notes").unwrap().version, "1.0.1");
    assert_eq!(host.place_of("notes"), Some(folder(&a)));
    assert!(host.inner.slot(&ws, "notes").is_ok());
    assert!(host.grant_now(&ws, "notes").is_some());
}

#[tokio::test]
async fn a_copy_refused_because_another_holds_its_id_never_answers_for_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b, c) = (
        tmp.path().join("a"),
        tmp.path().join("b"),
        tmp.path().join("c"),
    );
    for dir in [&a, &b, &c] {
        write(dir, "notes");
    }
    // At start `b` is refused for `a`'s id; while Papote runs, `c` is too.
    let saved = [a.clone(), b.clone()];
    let none = GrantedPlaces::new();
    let (catalog, _) = Catalog::load_sources(&[], &saved, None, &none, &mut |_| {});
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    host.sync_local_folder(&c, true).await.unwrap();
    assert_eq!(host.place_of("notes"), Some(folder(&a)));

    // `a` goes: neither refused copy answers for the id until it is read again.
    host.sync_local_folder(&a, false).await.unwrap();
    assert_eq!(host.place_of("notes"), None);
    host.sync_local_folder(&c, true).await.unwrap();
    assert_eq!(host.place_of("notes"), Some(folder(&c)));
    // `b` read again now is refused for `c`'s id, and still does not answer.
    host.sync_local_folder(&b, true).await.unwrap();
    assert_eq!(host.place_of("notes"), Some(folder(&c)));
}

/// Writes `notes` 1.0.0 into `dir` with a `papote` range that leaves this Papote out.
fn write_left_out(dir: &Path) {
    let m = json!({ "id": "notes", "name": "notes", "version": "1.0.0", "api": 1,
        "papote": ">=99.0" });
    let file = dir.join("plugin.json");
    if let Ok(meta) = std::fs::metadata(&file) {
        let mut perms = meta.permissions();
        #[allow(
            clippy::permissions_set_readonly_false,
            reason = "an installed file, changed by hand"
        )]
        perms.set_readonly(false);
        std::fs::set_permissions(&file, perms).unwrap();
    }
    std::fs::write(file, m.to_string()).unwrap();
}

#[tokio::test]
async fn a_folder_refused_for_an_installed_id_read_again_still_does_not_answer_for_it() {
    use crate::installed::{Candidate, InstalledStore};
    use papote_core::plugin::install_plan::InstallScope;
    let tmp = tempfile::tempdir().unwrap();
    let installed = InstalledStore::new(&tmp.path().join("data"));
    let unpacked = tmp.path().join("unpacked");
    write(&unpacked, "notes");
    let origin = InstallOrigin::File {
        path: "C:/notes.zip".into(),
    };
    let candidate = Candidate {
        dir: unpacked,
        origin: origin.clone(),
        package_sha256: None,
    };
    let (found, local) = (Default::default(), Default::default());
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: "0.1.0",
        papote_range: None,
    };
    let plan = installed.plan(&candidate, &scope).unwrap();
    installed
        .apply(&candidate, &plan, &scope, Timestamp(1))
        .unwrap();
    // This Papote leaves the installed version out; the folder's copy is refused for its id.
    write_left_out(&installed.version_dir("notes", "1.0.0").unwrap());
    let mine = tmp.path().join("mine");
    write(&mine.join("notes"), "notes");
    let saved = [mine.clone()];
    let none = GrantedPlaces::new();
    let (catalog, _) = Catalog::load_sources(&[], &saved, Some(&installed), &none, &mut |_| {});
    let host = Host::new(catalog, Arc::new(RecordingSink::default()), "0.0.0-test");
    let place = Some(GrantPlace::Installed { origin });
    assert_eq!(host.place_of("notes"), place);

    // The folder's copy leaves this Papote out too now, and is read again.
    write_left_out(&mine.join("notes"));
    host.sync_local_folder(&mine, true).await.unwrap();
    assert_eq!(host.place_of("notes"), place);
}

#[test]
fn the_dev_loops_copy_given_at_start_runs_under_an_installed_copys_grant() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    write(&a, "notes");
    let installed = GrantPlace::Installed {
        origin: InstallOrigin::Source {
            id: "built-in".into(),
            key_fingerprint: "k".into(),
        },
    };
    let (host, ws) = host_with(&a, true, installed);

    assert!(matches!(
        host.place_of("notes"),
        Some(GrantPlace::Given { .. })
    ));
    assert!(host.inner.slot(&ws, "notes").is_ok());
}
