//! The deletion of a worktree's folder that git could not finish (`sweep.rs`): links removed as
//! links and never followed, dangling ones included, a held file named; and the end actions that
//! use it, on a folder git gave up on or no longer lists.

use std::path::Path;

use serde_json::json;

use super::branch_tests::commit;
use super::finish_tests::{assert_buried, end, ended, lab, plan, with_identity, worktree};
use super::push_tests::{bare, github, with_github};
use super::{TempDir, plugin, sh, write};
use crate::sweep::remove_tree;

/// A link to the folder `target` at `link`: a junction on Windows, as pnpm makes them (no
/// privilege needed), a symbolic link elsewhere.
pub fn link_dir(link: &Path, target: &Path) {
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output().unwrap();
        assert!(out.status.success(), "mklink /J: {}", String::from_utf8_lossy(&out.stderr));
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// A folder outside the tree, with a file a followed link would delete.
fn outside(lab: &TempDir) -> std::path::PathBuf {
    let dir = lab.path().join("outside");
    write(&dir, "keep.txt", "keep\n");
    write(&dir, "sub/deep.txt", "deep\n");
    dir
}

fn assert_outside_whole(dir: &Path) {
    assert_eq!(std::fs::read_to_string(dir.join("keep.txt")).unwrap(), "keep\n");
    assert_eq!(std::fs::read_to_string(dir.join("sub").join("deep.txt")).unwrap(), "deep\n");
}

#[test]
fn a_link_to_a_folder_is_removed_as_a_link_and_never_followed() {
    let lab = TempDir::new();
    let target = outside(&lab);
    let tree = lab.path().join("tree");
    write(&tree, "a/file.txt", "x\n");
    link_dir(&tree.join("a").join("node_modules").join("pkg"), &target);
    link_dir(&tree.join("top"), &target);
    remove_tree(&tree).unwrap();
    assert!(!tree.exists());
    assert_outside_whole(&target);
}

/// A file link too, where the system lets the test make one.
#[test]
fn a_link_to_a_file_is_removed_and_its_target_kept() {
    let lab = TempDir::new();
    let target = outside(&lab);
    let tree = lab.path().join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target.join("keep.txt"), tree.join("keep.lnk")).is_ok();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target.join("keep.txt"), tree.join("keep.lnk")).is_ok();
    remove_tree(&tree).unwrap();
    assert!(!tree.exists(), "made a link: {made}");
    assert_outside_whole(&target);
}

#[test]
fn a_dangling_link_is_removed() {
    let lab = TempDir::new();
    let gone = lab.path().join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    let tree = lab.path().join("tree");
    link_dir(&tree.join("node_modules").join(".pnpm").join("dead"), &gone);
    link_dir(&tree.join("node_modules").join("also-dead"), &gone);
    std::fs::remove_dir(&gone).unwrap();
    remove_tree(&tree).unwrap();
    assert!(!tree.exists());
    // A folder already gone is removed.
    remove_tree(&tree).unwrap();
}

/// A file a program holds without sharing delete is named, relative to the folder.
#[cfg(windows)]
#[test]
fn a_held_file_is_named() {
    use std::os::windows::fs::OpenOptionsExt;

    use crate::sweep::Stuck;
    let lab = TempDir::new();
    let tree = lab.path().join("tree");
    write(&tree, "logs/server.log", "running\n");
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(tree.join("logs").join("server.log")).unwrap();
    assert_eq!(remove_tree(&tree), Err(Stuck::Held("logs/server.log".to_owned())));
    drop(held);
    remove_tree(&tree).unwrap();
    assert!(!tree.exists());
}

/// Ignores `node_modules/` as a project would, so a removal without `--force` takes it.
fn ignore_node_modules(lab: &TempDir) {
    std::fs::write(lab.ws().join(".git").join("info").join("exclude"), "/.papote/work/\nnode_modules/\n").unwrap();
}

/// What pnpm leaves on Windows: junctions into the folder's own store, some dangling, and one
/// out of the folder.
fn pnpm_like(lab: &TempDir, folder: &Path) -> std::path::PathBuf {
    let target = outside(lab);
    let modules = folder.join("node_modules");
    write(&modules, ".pnpm/pkg@1/node_modules/pkg/index.js", "x\n");
    link_dir(&modules.join("pkg"), &modules.join(".pnpm").join("pkg@1").join("node_modules").join("pkg"));
    let dead = modules.join(".pnpm").join("dead@1");
    std::fs::create_dir_all(&dead).unwrap();
    link_dir(&modules.join("dead"), &dead);
    std::fs::remove_dir(&dead).unwrap();
    link_dir(&modules.join("elsewhere"), &target);
    target
}

/// What git leaves when its removal fails halfway: the worktree unregistered, its folder there.
fn unregister(lab: &TempDir) {
    std::fs::remove_dir_all(lab.ws().join(".git").join("worktrees").join("fix")).unwrap();
    assert!(!sh(&lab.ws(), &["worktree", "list"]).contains("fix"));
}

#[test]
fn links_are_listed_and_never_walked_into() {
    let lab = TempDir::new();
    let target = outside(&lab);
    let tree = lab.path().join("tree");
    write(&tree, "a/file.txt", "x\n");
    link_dir(&tree.join("a").join("node_modules").join("pkg"), &target);
    link_dir(&tree.join("top"), &target);
    let mut links = crate::sweep::links(&tree).unwrap();
    links.sort();
    assert_eq!(links, ["a/node_modules/pkg", "top"]);
    crate::sweep::remove_links(&tree, &links).unwrap();
    assert!(tree.join("a").join("file.txt").exists() && !tree.join("top").exists());
    assert_outside_whole(&target);
}

/// Makes `file` read-only (Windows' attribute; the mode's write bits elsewhere).
fn read_only(file: &Path) {
    let mut permissions = std::fs::metadata(file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(file, permissions).unwrap();
}

/// A read-only file, which Windows refuses to delete as it is, deep in the tree and as the root.
#[test]
fn read_only_files_are_deleted() {
    let lab = TempDir::new();
    let tree = lab.path().join("tree");
    write(&tree, "a/b/locked.txt", "x\n");
    write(&tree, "a/loose.txt", "y\n");
    read_only(&tree.join("a").join("b").join("locked.txt"));
    remove_tree(&tree).unwrap();
    assert!(!tree.exists());

    write(lab.path(), "alone.txt", "z\n");
    let alone = lab.path().join("alone.txt");
    read_only(&alone);
    remove_tree(&alone).unwrap();
    assert!(!alone.exists());
}

/// A root that is a link is removed as a link: what it points to stays whole.
#[test]
fn a_root_that_is_a_link_is_never_followed() {
    let lab = TempDir::new();
    let target = outside(&lab);
    let root = lab.path().join("root-link");
    link_dir(&root, &target);
    remove_tree(&root).unwrap();
    assert!(std::fs::symlink_metadata(&root).is_err());
    assert_outside_whole(&target);
}

/// Folders nested deep with nothing in them, and a root already gone, end with Ok.
#[test]
fn empty_nested_folders_and_a_missing_root_are_removed() {
    let lab = TempDir::new();
    let tree = lab.path().join("tree");
    std::fs::create_dir_all(tree.join("a").join("b").join("c").join("d")).unwrap();
    std::fs::create_dir_all(tree.join("e")).unwrap();
    remove_tree(&tree).unwrap();
    assert!(!tree.exists());
    assert_eq!(remove_tree(&lab.path().join("never-made")), Ok(()));
}

/// Names that climb out (`..`), or name the root itself, never reach outside it nor delete it.
#[test]
fn link_names_never_climb_out_of_the_root() {
    let lab = TempDir::new();
    let target = outside(&lab);
    let tree = lab.path().join("tree");
    write(&tree, "kept.txt", "x\n");
    let names: Vec<String> = ["../outside", "../outside/keep.txt", "..", ".", "", "/", "./..", "a/../../outside"].map(str::to_owned).into();
    crate::sweep::remove_links(&tree, &names).unwrap();
    assert_outside_whole(&target);
    assert_eq!(std::fs::read_to_string(tree.join("kept.txt")).unwrap(), "x\n");
}

/// A name that is a folder with files in it, not a link, is refused and kept whole.
#[test]
fn a_full_folder_named_as_a_link_is_refused_and_kept() {
    use crate::sweep::Stuck;
    let lab = TempDir::new();
    let tree = lab.path().join("tree");
    write(&tree, "real/file.txt", "x\n");
    let result = crate::sweep::remove_links(&tree, &["real".to_owned()]);
    assert!(matches!(&result, Err(Stuck::Failed(name, _) | Stuck::Denied(name)) if name == "real"), "{result:?}");
    assert_eq!(std::fs::read_to_string(tree.join("real").join("file.txt")).unwrap(), "x\n");
}

/// Listing the links of a folder that does not exist is an error naming the folder itself.
#[test]
fn listing_the_links_of_a_missing_folder_fails_on_the_root() {
    use crate::sweep::Stuck;
    let lab = TempDir::new();
    let result = crate::sweep::links(&lab.path().join("never-made"));
    assert!(matches!(&result, Err(Stuck::Failed(name, _)) if name.is_empty()), "{result:?}");
}

/// A tree with no link lists none; a dangling link is listed, never walked.
#[test]
fn links_lists_nothing_without_links_and_lists_a_dangling_one() {
    let lab = TempDir::new();
    let tree = lab.path().join("tree");
    write(&tree, "a/b/file.txt", "x\n");
    assert!(crate::sweep::links(&tree).unwrap().is_empty());
    let gone = lab.path().join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    link_dir(&tree.join("a").join("dead"), &gone);
    std::fs::remove_dir(&gone).unwrap();
    assert_eq!(crate::sweep::links(&tree).unwrap(), ["a/dead"]);
}

/// The bug: pnpm's junctions in an ignored `node_modules`, which git for Windows walks as
/// folders (deleting what they point to) and then fails on. Push and merge remove the links
/// first; nothing outside is touched.
#[test]
fn push_removes_a_folder_of_pnpm_links_without_git_following_them() {
    let lab = with_github();
    with_identity(&lab);
    ignore_node_modules(&lab);
    let mut p = github(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let target = pnpm_like(&lab, &folder);
    ended(&end(&mut p, "push", json!({})));
    assert!(!folder.exists());
    assert_outside_whole(&target);
    assert!(!sh(&lab.ws(), &["worktree", "list"]).contains("fix"));
}

#[test]
fn merge_removes_a_folder_of_pnpm_links_without_git_following_them() {
    let lab = lab();
    ignore_node_modules(&lab);
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let target = pnpm_like(&lab, &folder);
    ended(&end(&mut p, "merge", json!({ "how": "squash", "message": "Add b" })));
    assert!(!folder.exists());
    assert_outside_whole(&target);
}

/// An untracked link that is not ignored is left to git, which refuses a removal without
/// `--force` before deleting anything: nothing is followed.
#[test]
fn an_untracked_link_is_left_to_git_which_refuses_and_follows_nothing() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let workspace = sh(&lab.ws(), &["rev-parse", "--show-toplevel"]);
    let mut host = super::NativeHost::new(&lab);
    let mut git = crate::git::Git::new(&mut host, "/workspace", vec![workspace.clone()], 10_000);
    let facts = crate::finish::gather(&mut git, &workspace, ".papote/work/fix", "c_1").unwrap();
    let target = outside(&lab);
    link_dir(&folder.join("linked"), &target);
    let refusal = crate::finish_end::remove_folder(&mut git, &facts, false).unwrap_err();
    assert_eq!(refusal["reason"], "remove-failed", "{refusal}");
    assert!(std::fs::symlink_metadata(folder.join("linked")).is_ok());
    assert_outside_whole(&target);
}

#[test]
fn discard_deletes_the_folder_of_pnpm_links_without_following_them() {
    let lab = lab();
    ignore_node_modules(&lab);
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let target = pnpm_like(&lab, &folder);
    ended(&end(&mut p, "discard", json!({ "understand": true })));
    assert!(!folder.exists());
    assert_outside_whole(&target);
    assert_buried(&lab, "fix", "discarded");
}

#[test]
fn a_retry_deletes_a_folder_git_no_longer_lists_for_discard() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let target = pnpm_like(&lab, &folder);
    unregister(&lab);
    let planned = plan(&mut p, "discard", json!({}));
    assert!(planned["warnings"].to_string().contains("ending deletes it"), "{planned}");
    let answer = end(&mut p, "discard", json!({ "understand": true }));
    ended(&answer);
    assert_eq!(answer["warnings"], json!([]), "{answer}");
    assert!(!folder.exists());
    assert_outside_whole(&target);
}

#[test]
fn a_retry_deletes_a_folder_git_no_longer_lists_for_merge() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let target = pnpm_like(&lab, &folder);
    unregister(&lab);
    ended(&end(&mut p, "merge", json!({ "how": "squash", "message": "Add b" })));
    assert!(!folder.exists());
    assert_outside_whole(&target);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b");
    assert_buried(&lab, "fix", "merged");
}

#[test]
fn a_retry_deletes_a_folder_git_no_longer_lists_for_push() {
    let lab = with_github();
    with_identity(&lab);
    let mut p = github(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let target = pnpm_like(&lab, &folder);
    unregister(&lab);
    let message = ended(&end(&mut p, "push", json!({})));
    assert!(message.contains("origin/papote/fix"), "{message}");
    assert_eq!(sh(&bare(&lab), &["log", "-1", "--format=%s", "papote/fix"]), "Add b");
    assert!(!folder.exists());
    assert_outside_whole(&target);
    assert_buried(&lab, "fix", "pushed");
}

/// A removal without `--force` that git refuses (an untracked file it would lose) deletes
/// nothing: git still lists the worktree.
#[test]
fn a_removal_git_refuses_before_deleting_keeps_the_folder() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let workspace = sh(&lab.ws(), &["rev-parse", "--show-toplevel"]);
    let mut host = super::NativeHost::new(&lab);
    let mut git = crate::git::Git::new(&mut host, "/workspace", vec![workspace.clone()], 10_000);
    let facts = crate::finish::gather(&mut git, &workspace, ".papote/work/fix", "c_1").unwrap();
    assert!(facts.folder.is_some() && !facts.stray);
    // Written after the checks, as an agent still at work would.
    write(&folder, "late.txt", "written after the check\n");
    let refusal = crate::finish_end::remove_folder(&mut git, &facts, false).unwrap_err();
    assert_eq!(refusal["reason"], "remove-failed", "{refusal}");
    let message = refusal["message"].as_str().unwrap();
    assert!(message.contains("modified or untracked") && !message.contains("holds"), "{message}");
    assert!(folder.join("late.txt").exists());
}
