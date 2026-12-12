use super::*;
use std::fs;
use std::path::Path;

fn file(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// Makes `link` a link to the folder `target`: a junction on Windows (no right needed), a
/// symbolic link elsewhere. False when the system refused.
pub fn folder_link(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        // cmd reads a forward slash as a switch.
        let back = |p: &Path| p.to_string_lossy().replace('/', "\\");
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(back(link))
            .arg(back(target))
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

#[test]
fn sizes_files_and_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("r");
    file(&root.join("a.bin"), 100);
    file(&root.join("sub/b.bin"), 50);
    file(&root.join("sub/deeper/c.bin"), 7);
    let w = walk(&root, 0, 0).unwrap();
    assert_eq!((w.size, w.files, w.unreadable), (157, 3, 0));
    assert_eq!(w.nodes.len(), 1, "only the start at keep 0");
    assert_eq!(w.nodes[0].path, root);
    assert!(w.nodes[0].folder);
}

#[test]
fn a_missing_path_is_none_and_a_file_is_its_length() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(walk(&tmp.path().join("gone"), 0, 0).is_none());
    file(&tmp.path().join("f"), 42);
    let w = walk(&tmp.path().join("f"), 0, 0).unwrap();
    assert_eq!((w.size, w.files), (42, 1));
    assert!(!w.nodes[0].folder);
}

#[test]
fn keeps_nodes_down_to_the_levels_asked_over_the_floor() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    file(&root.join("big/one/x"), 300);
    file(&root.join("big/one/two/y"), 300);
    file(&root.join("small/z"), 10);
    let w = walk(&root, 2, 100).unwrap();
    let mut kept: Vec<_> = w
        .nodes
        .iter()
        .map(|n| n.path.strip_prefix(&root).unwrap().to_path_buf())
        .collect();
    kept.sort();
    let want: Vec<std::path::PathBuf> = ["", "big", "big/one"].iter().map(Into::into).collect();
    assert_eq!(
        kept, want,
        "level 3 (two, x) is too deep; small is under the floor"
    );
}

#[test]
fn never_follows_a_junction_or_symlink() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    file(&outside.join("huge.bin"), 10_000);
    let root = tmp.path().join("worktree");
    file(&root.join("own.bin"), 10);
    fs::create_dir_all(root.join("node_modules")).unwrap();
    let link = root.join("node_modules").join("dep");
    if !folder_link(&outside, &link) {
        eprintln!("skipped: this system cannot make a folder link here");
        return;
    }
    assert!(link.join("huge.bin").exists(), "the link works");
    let meta = fs::symlink_metadata(&link).unwrap();
    assert!(is_link(&meta), "a junction or symlink reads as a link");
    let w = walk(&root, 3, 0).unwrap();
    assert_eq!(w.size, 10, "the linked folder is not counted");
    assert_eq!(w.files, 1);
    // A walk starting on the link itself does not follow it either.
    assert_eq!(walk(&link, 0, 0).unwrap().size, 0);
    // A loop back to an ancestor ends.
    let looped = root.join("loop");
    if folder_link(&root, &looped) {
        assert_eq!(walk(&root, 3, 0).unwrap().size, 10);
    }
}

#[test]
fn largest_lists_the_deepest_items_over_the_threshold() {
    let node = |p: &str, size| Node {
        path: p.into(),
        size,
        folder: true,
    };
    let nodes = [
        node("w", 900),
        node("w/a", 700),
        node("w/a/target", 650),
        node("w/b", 200),
        node("d/papote.db", 300),
        node("d/compiled", 260),
        node("d/compiled/x", 100),
    ];
    let listed: Vec<&str> = largest(nodes.iter(), 250, 10)
        .into_iter()
        .map(|i| nodes[i].path.to_str().unwrap())
        .collect();
    assert_eq!(listed, ["w/a/target", "d/papote.db", "d/compiled"]);
    assert_eq!(largest(nodes.iter(), 250, 1), [2]);
    assert!(largest(nodes.iter(), 10_000, 10).is_empty());
}
