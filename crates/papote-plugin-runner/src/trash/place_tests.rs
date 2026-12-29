//! A restore placed through held folders: nothing outside is reached, whatever is swapped in on
//! the way, and nothing there is replaced.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::preopen::Held;

/// Makes a link to a folder, or `None` when this machine gives no right to.
fn dir_link(target: &Path, link: &Path) -> Option<()> {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    made.ok()
}

/// `dir` held, as the restore holds the folder it puts an item back into.
fn held(dir: &Path) -> (Held, Folder) {
    let held = Held::open(dir).unwrap();
    let folder = Folder::root(held.file().unwrap(), dir);
    (held, folder)
}

/// An undo copy: a folder with a file and a subfolder holding one.
fn copy_in(dir: &Path) -> PathBuf {
    let copy = dir.join("copy");
    std::fs::create_dir_all(copy.join("sub")).unwrap();
    std::fs::write(copy.join("a.txt"), "a").unwrap();
    std::fs::write(copy.join("sub/b.txt"), "b").unwrap();
    copy
}

#[test]
fn a_tree_is_placed_whole_through_the_folder_held_and_the_copy_removed() {
    let dir = tempfile::tempdir().unwrap();
    let copy = copy_in(dir.path());
    let into = dir.path().join("into");
    std::fs::create_dir(&into).unwrap();
    let (_held, folder) = held(&into);
    move_into(&copy, folder, OsStr::new("back"), &|| true).unwrap();
    assert_eq!(
        std::fs::read_to_string(into.join("back/sub/b.txt")).unwrap(),
        "b"
    );
    assert!(!copy.exists());
}

#[test]
fn a_failed_check_after_placing_keeps_the_undo_copy() {
    let dir = tempfile::tempdir().unwrap();
    let copy = copy_in(dir.path());
    let into = dir.path().join("into");
    std::fs::create_dir(&into).unwrap();
    let (_held, folder) = held(&into);
    assert!(move_into(&copy, folder, OsStr::new("back"), &|| false).is_err());
    assert!(copy.join("sub/b.txt").exists(), "the undo copy is kept");
}

/// The folder held is renamed away and a link to a folder outside takes its name: on Unix the
/// item still goes into the folder held, wherever it is now, and never through the link; on
/// Windows the folder held cannot be renamed at all.
#[test]
fn a_link_swapped_in_for_the_folder_held_redirects_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let copy = copy_in(dir.path());
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let into = dir.path().join("ws/into");
    std::fs::create_dir_all(&into).unwrap();
    let (_held, folder) = held(&into);
    let moved = dir.path().join("ws/moved");
    if cfg!(windows) {
        assert!(std::fs::rename(&into, &moved).is_err(), "pinned while held");
        assert!(std::fs::rename(dir.path().join("ws"), dir.path().join("ws2")).is_err());
        return;
    }
    std::fs::rename(&into, &moved).unwrap();
    if dir_link(&outside, &into).is_none() {
        return;
    }
    move_into(&copy, folder, OsStr::new("back"), &|| true).unwrap();
    assert_eq!(
        std::fs::read_dir(&outside).unwrap().count(),
        0,
        "nothing outside"
    );
    assert_eq!(
        std::fs::read_to_string(moved.join("back/a.txt")).unwrap(),
        "a"
    );
}

#[test]
fn a_link_at_the_name_is_never_followed_nor_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let copy = copy_in(dir.path());
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let into = dir.path().join("into");
    std::fs::create_dir(&into).unwrap();
    if dir_link(&outside, &into.join("back")).is_none() {
        return;
    }
    let (_held, folder) = held(&into);
    let moved = move_into(&copy, folder, OsStr::new("back"), &|| true);
    assert_eq!(
        moved.map_err(|e| e.kind()),
        Err(io::ErrorKind::AlreadyExists)
    );
    assert_eq!(
        std::fs::read_dir(&outside).unwrap().count(),
        0,
        "nothing outside"
    );
    assert!(copy.join("a.txt").exists(), "the undo copy is kept");
    // Opened as itself, a link is never a folder to work in.
    let (_held, folder) = held(&into);
    assert!(folder.open_dir(OsStr::new("back")).is_err());
}

#[test]
fn a_copy_that_cannot_be_placed_whole_leaves_nothing_behind_and_nothing_it_did_not_make() {
    let dir = tempfile::tempdir().unwrap();
    let copy = copy_in(dir.path());
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    // A link in the copy fails the placing, after some of it was placed or before.
    if dir_link(&outside, &copy.join("sub/z-link")).is_none() {
        return;
    }
    let into = dir.path().join("into");
    std::fs::create_dir(&into).unwrap();
    let (_held, folder) = held(&into);
    assert!(move_into(&copy, folder, OsStr::new("back"), &|| true).is_err());
    assert_eq!(std::fs::read_dir(&into).unwrap().count(), 0, "no half copy");
    assert!(copy.join("sub/b.txt").exists(), "the copy stays");

    // What was at the place first is never removed by a failed restore.
    std::fs::create_dir(into.join("back")).unwrap();
    std::fs::write(into.join("back/mine.txt"), "mine").unwrap();
    let (_held, folder) = held(&into);
    assert!(move_into(&copy, folder, OsStr::new("back"), &|| true).is_err());
    assert_eq!(
        std::fs::read_to_string(into.join("back/mine.txt")).unwrap(),
        "mine"
    );
}
