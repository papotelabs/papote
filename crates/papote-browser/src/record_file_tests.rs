//! The helpers that make a film's files: an entry is removed itself, never what it leads to,
//! and a new file is new whatever was at its name.

use super::*;
use crate::record::link_tests::folder_link;

#[test]
fn a_new_file_replaces_a_leftover_and_a_hard_link_without_touching_the_other_name() {
    let dir = tempfile::tempdir().expect("a folder");
    let (at, other) = (dir.path().join("a.part"), dir.path().join("other"));
    std::fs::write(&at, b"a leftover").expect("a leftover");
    drop(fresh(&at).expect("new"));
    assert_eq!(std::fs::read(&at).expect("the new file"), b"");

    std::fs::remove_file(&at).expect("removed");
    std::fs::write(&other, b"kept").expect("the other name");
    std::fs::hard_link(&other, &at).expect("a hard link");
    let mut file = fresh(&at).expect("new");
    std::io::Write::write_all(&mut file, b"new").expect("written");
    assert_eq!(std::fs::read(&other).expect("the other name"), b"kept");
    assert_eq!(std::fs::read(&at).expect("the new file"), b"new");
}

#[test]
fn removing_a_folder_link_leaves_what_it_leads_to() {
    let dir = tempfile::tempdir().expect("a folder");
    let real = dir.path().join("real");
    std::fs::create_dir(&real).expect("a folder");
    std::fs::write(real.join("kept"), b"kept").expect("a file in it");
    let link = dir.path().join("link");
    folder_link(&link, &real);
    remove_entry(&link).expect("the link goes");
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert_eq!(std::fs::read(real.join("kept")).expect("kept"), b"kept");
}

#[test]
fn a_folder_with_files_is_not_removed_and_nothing_there_is_done() {
    let dir = tempfile::tempdir().expect("a folder");
    let full = dir.path().join("full");
    std::fs::create_dir(&full).expect("a folder");
    std::fs::write(full.join("kept"), b"kept").expect("a file in it");
    assert!(remove_entry(&full).is_err());
    assert!(
        fresh(&full).is_err(),
        "no new file where a folder holds files"
    );
    assert!(full.join("kept").exists());
    remove_entry(&dir.path().join("none")).expect("nothing there");
}

/// A real temporary folder, as the host's canonical paths are.
fn real() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().canonicalize().expect("a real path");
    (dir, path)
}

/// A `.part` of `path` that holds `bytes`.
async fn written(path: &Path, bytes: &[u8]) -> Part {
    let mut part = Part::open(path.to_path_buf()).await.expect("a .part");
    part.append(bytes).await.expect("appended");
    part.flush().await.expect("flushed");
    part
}

#[tokio::test]
async fn a_path_filmed_already_is_refused_and_its_film_untouched() {
    let (_dir, root) = real();
    let path = root.join("a.webm");
    let first = written(&path, b"first").await;
    for again in [path.clone(), root.join("A.WEBM")] {
        let why = Part::open(again).await.err().expect("a second film");
        assert!(why.contains("being recorded already"), "{why}");
    }
    let part = beside(&path, ".part");
    assert_eq!(std::fs::read(&part).expect("the first's .part"), b"first");
    assert_eq!(first.save(1000).await.expect("saved"), 5);
    assert_eq!(std::fs::read(&path).expect("the film"), b"first");
    let next = Part::open(path).await.expect("free once saved");
    next.discard().await;
    assert!(!part.exists());
}

#[tokio::test]
async fn a_missing_folder_is_not_made() {
    let (_dir, root) = real();
    let why = Part::open(root.join("none").join("a.webm")).await.err();
    assert!(why.expect("refused").contains("cannot be read"));
    assert!(!root.join("none").exists(), "the host makes the folders");
}

#[tokio::test]
async fn a_saved_film_replaces_a_file_at_the_target_whole() {
    let (_dir, root) = real();
    let path = root.join("a.webm");
    std::fs::write(&path, b"an older video, longer than the film").expect("an old file");
    let part = written(&path, b"film").await;
    assert_eq!(part.save(1000).await.expect("saved"), 4);
    assert_eq!(std::fs::read(&path).expect("the film"), b"film");
    assert!(!beside(&path, ".part").exists());
    assert!(!beside(&path, ".saving").exists());
}

#[tokio::test]
async fn a_rename_that_fails_leaves_the_target_and_keeps_the_part() {
    let (_dir, root) = real();
    let path = root.join("a.webm");
    // A folder holding a file came at the target: nothing is renamed over it.
    std::fs::create_dir(&path).expect("a folder at the target");
    std::fs::write(path.join("kept"), b"kept").expect("a file in it");
    let part = written(&path, b"film").await;
    let why = part.save(1000).await.expect_err("not renamed");
    assert!(why.contains("stays in"), "{why}");
    assert_eq!(std::fs::read(path.join("kept")).expect("kept"), b"kept");
    let part = beside(&path, ".part");
    assert_eq!(std::fs::read(&part).expect("the .part"), b"film");
    assert!(!beside(&path, ".saving").exists());
}

#[test]
fn a_folder_swapped_for_a_link_is_not_the_same_way() {
    let (_dir, root) = real();
    let (videos, outside) = (root.join("videos"), root.join("outside"));
    std::fs::create_dir(&videos).expect("a folder");
    std::fs::create_dir(&outside).expect("a folder");
    let path = videos.join("a.webm");
    let folder = folder_of(&path).expect("its real path");
    let part = beside(&path, ".part");
    assert!(same_way(&path, &folder, &part).is_ok());
    std::fs::rename(&videos, root.join("moved")).expect("moved");
    folder_link(&videos, &outside);
    let why = same_way(&path, &folder, &part).expect_err("changed");
    assert!(why.contains("changed"), "{why}");
}

#[test]
fn a_held_folder_takes_a_rename_in_it_and_stays_where_it_is() {
    let (_dir, root) = real();
    let videos = root.join("videos");
    std::fs::create_dir(&videos).expect("a folder");
    std::fs::write(videos.join("a.webm.saving"), b"film").expect("the copy");
    {
        // Let go at the end of the block (a value with nothing to drop off Windows).
        let _held = pin(&videos).expect("held");
        // As `save` does while it holds the folder.
        std::fs::rename(videos.join("a.webm.saving"), videos.join("a.webm")).expect("renamed");
        remove_entry(&videos.join("a.webm.part")).expect("nothing there");
        #[cfg(windows)]
        assert!(
            std::fs::rename(&videos, root.join("moved")).is_err(),
            "a held folder is not moved"
        );
    }
    std::fs::rename(&videos, root.join("moved")).expect("free once let go");
    assert_eq!(
        std::fs::read(root.join("moved").join("a.webm")).expect("the film"),
        b"film"
    );
}

#[test]
fn a_verbatim_path_is_the_same_as_its_plain_spelling() {
    assert_eq!(
        plain(Path::new(r"\\?\C:\ws\a.webm")),
        Path::new(r"C:\ws\a.webm")
    );
    assert_eq!(
        plain(Path::new(r"\\?\UNC\host\share\a")),
        Path::new(r"\\host\share\a")
    );
    assert_eq!(plain(Path::new("/ws/a.webm")), Path::new("/ws/a.webm"));
}
