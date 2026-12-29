//! `plugin.reveal`'s command lines on each system, and the folder it pins: a file or a link is
//! shown by its folder, and a pinned folder cannot be swapped.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use std::ffi::OsString;

fn args(os: Os, folder: &str) -> Vec<OsString> {
    manager(os, Path::new(folder)).1
}

/// What `pin` should give for `dir`: its real path, as plain as `pin` makes it.
fn real(dir: &Path) -> PathBuf {
    plain(&std::fs::canonicalize(dir).unwrap()).unwrap()
}

#[test]
fn the_file_manager_selects_or_reveals_the_folder_and_never_opens_it() {
    let windows = manager(Os::Windows, Path::new(r"C:\a b\data"));
    assert!(windows.0.ends_with("explorer.exe"), "{windows:?}");
    assert_eq!(
        windows.1,
        [OsString::from("/select,"), r"C:\a b\data".into()]
    );
    assert_eq!(
        manager(Os::Mac, Path::new("/Users/me/data")),
        (
            PathBuf::from("/usr/bin/open"),
            vec![OsString::from("-R"), "/Users/me/data".into()]
        )
    );
    // No file matches a trailing separator, so one swapped in is never opened.
    assert_eq!(args(Os::Other, "/home/me/data"), ["/home/me/data/"]);
    assert_eq!(args(Os::Other, "/"), ["/"]);
}

#[test]
fn explorers_path_is_always_quoted_and_no_other_manager_argument_is() {
    let windows = manager_spec(Os::Windows, Path::new(r"C:\a,b\data"));
    assert_eq!(windows.always_quoted_args(), [1]);
    assert_eq!(windows.arg_list()[1], OsString::from(r"C:\a,b\data"));
    assert!(
        manager_spec(Os::Mac, Path::new("/Users/me/a,b"))
            .always_quoted_args()
            .is_empty()
    );
    assert!(
        manager_spec(Os::Other, Path::new("/home/me/a,b"))
            .always_quoted_args()
            .is_empty()
    );
}

#[test]
fn an_app_bundle_is_refused_on_macos_only() {
    for name in ["/Applications/Calculator.app", "/Users/me/Downloads/x.APP"] {
        let err = refuse_bundle(Os::Mac, Path::new(name)).unwrap_err();
        assert_eq!(err.code, codes::INVALID_PARAMS, "{name}");
    }
    assert!(refuse_bundle(Os::Mac, Path::new("/Users/me/apps")).is_ok());
    assert!(refuse_bundle(Os::Other, Path::new("/home/me/x.app")).is_ok());
}

#[test]
fn a_file_is_shown_by_its_folder_and_a_missing_path_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(pin(&file).unwrap().real, real(dir.path()));
    assert_eq!(pin(dir.path()).unwrap().real, real(dir.path()));
    let err = pin(&dir.path().join("none")).unwrap_err();
    assert_eq!(err.code, codes::NOT_FOUND);
}

#[tokio::test]
async fn a_link_is_shown_by_the_folder_holding_it_never_followed() {
    let dir = tempfile::tempdir().unwrap();
    let (inside, target) = (dir.path().join("inside"), dir.path().join("target"));
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir_all(&target).unwrap();
    let link = inside.join("link");
    crate::fs_read::tests::link_to(&link, &target).await;
    assert_eq!(pin(&link).unwrap().real, real(&inside));
}

#[cfg(windows)]
#[test]
fn a_pinned_folder_cannot_be_renamed_or_removed_until_it_is_let_go() {
    let dir = tempfile::tempdir().unwrap();
    let above = dir.path().join("above");
    let shown = above.join("shown");
    std::fs::create_dir_all(&shown).unwrap();
    let pinned = pin(&shown).unwrap();
    // What a plugin would do to put an executable in its place, or a folder above it.
    assert!(std::fs::rename(&shown, dir.path().join("moved")).is_err());
    assert!(std::fs::remove_dir(&shown).is_err());
    assert!(std::fs::rename(&above, dir.path().join("moved-above")).is_err());
    drop(pinned);
    std::fs::rename(&shown, dir.path().join("moved")).unwrap();
}

#[cfg(windows)]
#[test]
fn a_verbatim_disk_path_is_made_plain_and_a_share_is_refused() {
    assert_eq!(
        plain(Path::new(r"\\?\C:\Users\me\data")),
        Some(PathBuf::from(r"C:\Users\me\data"))
    );
    assert_eq!(plain(Path::new(r"\\?\C:\")), Some(PathBuf::from(r"C:\")));
    assert_eq!(plain(Path::new(r"\\?\UNC\host\share\x")), None);
    assert_eq!(plain(Path::new(r"\\host\share\x")), None);
    assert_eq!(plain(Path::new(r"\\.\pipe\x")), None);
}
