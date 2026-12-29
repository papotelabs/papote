use super::*;

fn folder(path: &str) -> GrantPlace {
    GrantPlace::Folder { path: path.into() }
}

fn given(path: &str) -> GrantPlace {
    GrantPlace::Given { path: path.into() }
}

fn source(id: &str, key: &str) -> GrantPlace {
    GrantPlace::Installed {
        origin: InstallOrigin::Source {
            id: id.into(),
            key_fingerprint: key.into(),
        },
    }
}

fn file(path: &str) -> GrantPlace {
    GrantPlace::Installed {
        origin: InstallOrigin::File { path: path.into() },
    }
}

fn recovered() -> GrantPlace {
    GrantPlace::Installed {
        origin: InstallOrigin::Recovered,
    }
}

#[test]
fn the_same_folder_fits_whether_saved_or_given() {
    assert!(fits(&folder("/p/notes"), &folder("/p/notes")));
    assert!(fits(&given("/p/notes"), &folder("/p/notes")));
    assert!(fits(&folder("/p/notes"), &given("/p/notes")));
    assert!(!fits(&folder("/a/notes"), &folder("/b/notes")));
}

#[cfg(windows)]
#[test]
fn a_folder_is_compared_without_case_on_windows() {
    assert!(fits(&folder(r"C:\P\Notes"), &folder(r"c:\p\notes")));
}

#[test]
fn a_copy_given_at_start_takes_a_given_or_installed_grant_never_a_saved_folders() {
    assert!(fits(
        &given("/repo/plugins/git"),
        &given("/worktree/plugins/git")
    ));
    assert!(fits(&source("built-in", "k1"), &given("/repo/plugins/git")));
    assert!(fits(&file("/d/git.zip"), &given("/repo/plugins/git")));
    assert!(!fits(&folder("/mine/git"), &given("/repo/plugins/git")));
}

#[test]
fn a_saved_folder_takes_only_its_own_grant() {
    assert!(!fits(&given("/repo/plugins/git"), &folder("/mine/git")));
    assert!(!fits(&source("built-in", "k1"), &folder("/mine/git")));
}

#[test]
fn an_installed_copy_never_takes_a_folders_grant() {
    assert!(!fits(&folder("/mine/dash"), &source("papote", "k1")));
    assert!(!fits(&given("/repo/plugins/dash"), &file("/d/dash.zip")));
    assert!(!fits(&folder("/mine/dash"), &recovered()));
}

#[test]
fn installed_copies_fit_by_source_key_or_file() {
    assert!(
        fits(&source("papote", "k1"), &source("papote", "k2")),
        "same source"
    );
    assert!(fits(&source("old", "k1"), &source("new", "k1")), "same key");
    assert!(!fits(&source("papote", "k1"), &source("other", "k2")));
    assert!(fits(&file("/d/x.zip"), &file("/d/x.zip")));
    assert!(!fits(&file("/d/x.zip"), &file("/e/x.zip")));
    assert!(
        !fits(&source("papote", "k1"), &file("/d/x.zip")),
        "a zip over a sourced install"
    );
    assert!(!fits(&file("/d/x.zip"), &source("papote", "k1")));
}

#[test]
fn a_recovered_copy_takes_any_installed_grant_and_a_recovered_grant_only_such_a_copy() {
    assert!(fits(&source("papote", "k1"), &recovered()));
    assert!(fits(&file("/d/x.zip"), &recovered()));
    assert!(fits(&recovered(), &recovered()));
    assert!(!fits(&recovered(), &source("papote", "k1")));
    assert!(!fits(&recovered(), &file("/d/x.zip")));
}

#[test]
fn an_unknown_place_fits_nothing() {
    for now in [
        folder("/p"),
        given("/p"),
        source("papote", "k"),
        recovered(),
    ] {
        assert!(!fits(&GrantPlace::Unknown, &now), "{now:?}");
        assert!(!fits(&now, &GrantPlace::Unknown), "{now:?}");
    }
}

fn grant_at(place: Option<GrantPlace>) -> PluginGrant {
    let m = crate::plugin::manifest::parse(
        r#"{ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1 }"#,
    )
    .unwrap();
    PluginGrant {
        place,
        ..PluginGrant::of(&m, crate::time::Timestamp(0))
    }
}

#[test]
fn a_grant_not_looked_at_yet_or_a_plugin_not_found_is_not_held_back_here() {
    assert_eq!(held_back(&grant_at(None), Some(&folder("/b/notes"))), None);
    assert_eq!(held_back(&grant_at(Some(folder("/a/notes"))), None), None);
    assert_eq!(
        held_back(
            &grant_at(Some(folder("/a/notes"))),
            Some(&folder("/a/notes"))
        ),
        None
    );
}

#[test]
fn a_held_back_grant_says_whom_it_was_given_to_this_copy_and_the_way_out() {
    let why = held_back(
        &grant_at(Some(folder(r"C:\a\notes"))),
        Some(&folder(r"C:\b\notes")),
    )
    .unwrap();
    assert_eq!(
        why,
        r"its permissions here were given to the copy in C:\a\notes, and this copy is in C:\b\notes: remove it from this workspace and add it again to give them to this one"
    );
    let why = held_back_reason(&folder("/mine/dash"), &source("papote", "k1"));
    assert!(why.contains("the copy in /mine/dash"), "{why}");
    assert!(why.contains("installed from the source papote"), "{why}");
    let why = held_back_reason(&source("a", "k1"), &file("/d/x.zip"));
    assert!(
        why.contains("from the source a") && why.contains("the file /d/x.zip"),
        "{why}"
    );
    let why = held_back_reason(&GrantPlace::Unknown, &given("/p"));
    assert!(
        why.contains("a copy Papote did not find when it was updated"),
        "{why}"
    );
}

#[test]
fn a_place_reads_and_writes_as_the_shell_sees_it() {
    let json = serde_json::to_value(folder("/p/notes")).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "kind": "folder", "path": "/p/notes" })
    );
    let installed = serde_json::to_value(source("papote", "k1")).unwrap();
    assert_eq!(
        installed,
        serde_json::json!({ "kind": "installed",
            "origin": { "kind": "source", "id": "papote", "keyFingerprint": "k1" } })
    );
    let back: GrantPlace = serde_json::from_value(installed).unwrap();
    assert_eq!(back, source("papote", "k1"));
    assert_eq!(
        serde_json::to_value(GrantPlace::Unknown).unwrap(),
        serde_json::json!({ "kind": "unknown" })
    );
}
