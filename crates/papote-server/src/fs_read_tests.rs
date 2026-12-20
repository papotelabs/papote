//! The selector's disk reads on a temporary folder: sorting, the cap, hidden entries, and the
//! walk that refuses links (a junction on Windows, a symbolic link elsewhere).

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use std::fs;

/// Makes `link` a junction (Windows; `mklink /J` needs no privilege) or a symbolic link to
/// `target`.
pub(crate) async fn link_to(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        let spec = papote_process::Spec::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target);
        let status = papote_process::spawn(&spec).unwrap().wait().await.unwrap();
        assert!(status.success(), "mklink /J failed");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

fn names(entries: &[FsEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn folders_come_first_then_names_without_regard_to_case() {
    let tmp = tempfile::tempdir().unwrap();
    for f in ["b.txt", "A.txt", "c.txt"] {
        fs::write(tmp.path().join(f), "xy").unwrap();
    }
    for d in ["zeta", "Alpha", "beta"] {
        fs::create_dir(tmp.path().join(d)).unwrap();
    }
    let (entries, more) = list(tmp.path(), Links::Follow, false, 100).unwrap();
    assert_eq!(
        names(&entries),
        ["Alpha", "beta", "zeta", "A.txt", "b.txt", "c.txt"]
    );
    assert_eq!(more, 0);
    let file = entries.iter().find(|e| e.name == "b.txt").unwrap();
    assert_eq!((file.kind, file.size), (FsKind::File, Some(2)));
    assert!(file.modified.is_some());
    let folder = &entries[0];
    assert_eq!((folder.kind, folder.size), (FsKind::Folder, None));
}

#[test]
fn the_cap_keeps_the_first_in_order_and_counts_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    for i in 0..7 {
        fs::write(tmp.path().join(format!("f{i}")), "").unwrap();
    }
    fs::create_dir(tmp.path().join("z-folder")).unwrap();
    let (entries, more) = list(tmp.path(), Links::Follow, false, 3).unwrap();
    // The folder survives the cap: folders sort first.
    assert_eq!(names(&entries), ["z-folder", "f0", "f1"]);
    assert_eq!(more, 5);
}

#[test]
fn hidden_entries_are_listed_only_when_asked() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join(".git")).unwrap();
    fs::write(tmp.path().join("seen"), "").unwrap();
    let (entries, _) = list(tmp.path(), Links::Follow, false, 100).unwrap();
    assert_eq!(names(&entries), ["seen"]);
    let (entries, _) = list(tmp.path(), Links::Follow, true, 100).unwrap();
    assert_eq!(names(&entries), [".git", "seen"]);
    assert!(entries[0].hidden && !entries[1].hidden);
}

#[test]
fn a_file_or_a_missing_folder_cannot_be_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a.txt");
    fs::write(&file, "").unwrap();
    let e = list(&file, Links::Follow, false, 10).unwrap_err();
    assert_eq!(e.reason, FsErrorReason::NotAFolder);
    let e = list(&tmp.path().join("gone"), Links::Follow, false, 10).unwrap_err();
    assert_eq!(e.reason, FsErrorReason::NotFound);
}

#[tokio::test]
async fn a_link_is_followed_for_the_shell_and_refused_for_a_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, outside) = (tmp.path().join("root"), tmp.path().join("outside"));
    fs::create_dir_all(root.join("inner")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "x").unwrap();
    link_to(&root.join("door"), &outside).await;

    let (entries, _) = list(&root, Links::Follow, false, 10).unwrap();
    let door = entries.iter().find(|e| e.name == "door").unwrap();
    assert_eq!((door.kind, door.link), (FsKind::Folder, true));
    let (entries, _) = list(&root, Links::Refuse, false, 10).unwrap();
    let door = entries.iter().find(|e| e.name == "door").unwrap();
    assert_eq!((door.kind, door.link), (FsKind::Other, true));

    // The walk refuses the link and anything through it, existing or not.
    for path in [
        root.join("door"),
        root.join("door").join("secret.txt"),
        root.join("door").join("nothing"),
    ] {
        let e = walk(&root, &path).unwrap_err();
        assert_eq!(e.reason, FsErrorReason::OutsideGrant, "{}", path.display());
    }
    assert!(walk(&root, &root.join("inner")).is_ok());
    assert!(walk(&root, &root).is_ok());
    let e = walk(&root, &root.join("missing")).unwrap_err();
    assert_eq!(e.reason, FsErrorReason::NotFound);
}

#[tokio::test]
async fn a_root_that_is_itself_a_link_is_walked_from() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("real");
    fs::create_dir_all(real.join("src")).unwrap();
    let root = tmp.path().join("granted");
    link_to(&root, &real).await;
    assert!(walk(&root, &root.join("src")).is_ok());
}

/// Makes `dir` (a folder) a link to `target` in its place, as a program with write access to
/// the grant could between the walk and the read.
async fn swap_for_link(dir: &Path, target: &Path) {
    tokio::fs::remove_dir_all(dir).await.unwrap();
    link_to(dir, target).await;
}

#[tokio::test]
async fn a_folder_swapped_for_a_link_after_the_walk_is_not_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, outside) = (tmp.path().join("root"), tmp.path().join("outside"));
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub").join("mine.txt"), "").unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "x").unwrap();

    // Unswapped, the walked folder lists.
    let real = walk(&root, &root.join("sub")).unwrap();
    let (entries, _) = list_walked(&real, true, 10).unwrap();
    assert_eq!(names(&entries), ["mine.txt"]);

    // Swapped after the walk: the folder read is the checked one's name, now a link.
    swap_for_link(&root.join("sub"), &outside).await;
    let e = list_walked(&real, true, 10).unwrap_err();
    assert_eq!(e.reason, FsErrorReason::OutsideGrant);

    // And the whole call, walking afresh, refuses the link too.
    let e = list_within(&root, &root.join("sub"), true, 10).unwrap_err();
    assert_eq!(e.reason, FsErrorReason::OutsideGrant);
}

#[test]
fn stat_tells_files_from_folders() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("a.txt"), "abc").unwrap();
    let (kind, size, modified) = stat(&tmp.path().join("a.txt"), Links::Refuse).unwrap();
    assert_eq!((kind, size), (FsKind::File, Some(3)));
    assert!(modified.is_some());
    let (kind, size, _) = stat(tmp.path(), Links::Refuse).unwrap();
    assert_eq!((kind, size), (FsKind::Folder, None));
}

#[test]
fn the_top_holds_the_drives_or_the_root() {
    let top = top();
    assert!(!top.is_empty());
    assert!(top.iter().all(|e| e.kind == FsKind::Folder));
    if cfg!(windows) {
        assert!(
            top.iter()
                .all(|e| e.name.len() == 3 && e.name.ends_with(":\\"))
        );
    } else {
        assert_eq!(names(&top), ["/"]);
    }
}

#[cfg(windows)]
#[test]
fn a_path_is_shown_in_the_windows_form() {
    assert_eq!(
        normalise(Path::new(r"\\?\C:\Users\x")),
        PathBuf::from(r"C:\Users\x")
    );
    assert_eq!(
        normalise(Path::new("C:/Users/./x/")),
        PathBuf::from(r"C:\Users\x")
    );
}

#[test]
fn a_link_to_a_network_share_is_never_followed() {
    for share in [r"\\host\share", "//host/share"] {
        assert!(is_network_target(Path::new(share)), "{share}");
    }
    for local in ["../notes", "notes", "/home/me"] {
        assert!(!is_network_target(Path::new(local)), "{local}");
    }
    #[cfg(windows)]
    {
        for share in [r"\\?\UNC\host\share\x", r"\\.\pipe\x"] {
            assert!(is_network_target(Path::new(share)), "{share}");
        }
        for local in [r"\\?\C:\Users\me", r"C:\Users\me", r"\Users\me"] {
            assert!(!is_network_target(Path::new(local)), "{local}");
        }
    }
    // A path that is not a link counts as unreadable, so as not to be followed.
    let tmp = tempfile::tempdir().unwrap();
    assert!(reaches_network(tmp.path()));
}

#[cfg(unix)]
#[test]
fn a_listed_link_to_a_share_is_other_and_a_chain_is_read_to_its_end() {
    let tmp = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("//host/share", tmp.path().join("share")).unwrap();
    std::os::unix::fs::symlink("share", tmp.path().join("via")).unwrap();
    std::fs::create_dir(tmp.path().join("real")).unwrap();
    std::os::unix::fs::symlink("real", tmp.path().join("near")).unwrap();
    assert!(reaches_network(&tmp.path().join("via")));
    assert!(!reaches_network(&tmp.path().join("near")));
    let (entries, _) = list(tmp.path(), Links::Follow, false, 100).unwrap();
    let kind = |n: &str| entries.iter().find(|e| e.name == n).unwrap().kind;
    assert_eq!(kind("via"), FsKind::Other);
    assert_eq!(kind("near"), FsKind::Folder);
}

#[test]
fn a_drive_slow_to_answer_is_left_out_without_holding_the_others() {
    fn look(drive: &str) -> bool {
        if drive == "slow-drive" {
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
        drive != "no-drive"
    }
    let drives = || {
        ["fast-drive", "slow-drive", "no-drive"]
            .map(str::to_owned)
            .to_vec()
    };
    let started = std::time::Instant::now();
    let there = answering(drives(), look, std::time::Duration::from_millis(300));
    assert_eq!(there, ["fast-drive"]);
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    // Still being looked at: not asked again, so threads do not pile up on it.
    let again = answering(drives(), look, std::time::Duration::from_millis(300));
    assert_eq!(again, ["fast-drive"]);
}
