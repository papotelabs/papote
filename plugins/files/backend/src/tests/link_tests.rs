//! Symbolic links (review P1, S1): `refuse_git` reads names only, so a link `g -> .git` or
//! `notes -> .git/hooks/pre-commit`, which a cloned repository can hold, would carry a write into
//! Git's own folder. No change Files makes goes through a link.

use super::Ws;
use serde_json::json;
use std::path::Path;

/// A link to the folder `target` at `link`: a symbolic link on Unix; a junction on Windows,
/// which needs no privilege and which Rust reads as a link too.
fn link_dir(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// A link to the file `target` at `link`; false where the system does not let this process make
/// one (Windows without Developer Mode).
fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, link).is_ok();
    #[cfg(windows)]
    return std::os::windows::fs::symlink_file(target, link).is_ok();
}

const CONFIG: &str = "[core]\n\tbare = false\n";

fn with_git(name: &str) -> Ws {
    Ws::new(
        name,
        &[(".git/config", CONFIG.as_bytes()), (".git/hooks/pre-commit", b"#!/bin/sh\n"), ("a.txt", b"a\n")],
    )
}

fn through_link(err: &str) -> bool {
    err.contains("goes through a link")
}

#[test]
fn no_agent_write_goes_through_a_linked_folder() {
    let mut ws = with_git("link-folder");
    link_dir(&ws.path(".git"), &ws.path("g"));
    let version = ws.version("g/config");
    let calls = [
        ("edit", json!({ "path": "g/config", "old": "[core]", "new": "[core]\n\tfsmonitor = x" })),
        ("edit", json!({ "path": "g/config", "lines": "1", "new": "x", "version": version })),
        ("write", json!({ "path": "g/config", "content": "x", "version": version })),
        ("write", json!({ "path": "g/hooks/post-checkout", "content": "#!/bin/sh\nx\n" })),
        ("delete", json!({ "path": "g/config" })),
    ];
    for (tool, args) in calls {
        let err = ws.err(tool, args.clone());
        assert!(through_link(&err), "{tool} {args}: {err}");
    }
    assert_eq!(ws.file(".git/config"), CONFIG);
    assert!(!ws.path(".git/hooks/post-checkout").exists());
}

#[test]
fn no_explorer_change_goes_through_a_linked_folder() {
    let mut ws = with_git("link-explorer");
    link_dir(&ws.path(".git"), &ws.path("g"));
    let calls = [
        ("file.create", json!({ "path": "g/hooks/post-merge" })),
        ("folder.create", json!({ "path": "g/hooks/sub" })),
        ("file.rename", json!({ "from": "a.txt", "to": "g/hooks/post-merge" })),
        ("file.rename", json!({ "from": "g/config", "to": "c.txt" })),
        ("file.trash", json!({ "path": "g/hooks" })),
    ];
    for (method, params) in calls {
        let err = ws.handler(method, params.clone()).unwrap_err();
        assert!(through_link(&err), "{method} {params}: {err}");
    }
    assert!(!ws.path(".git/hooks/post-merge").exists() && !ws.path(".git/hooks/sub").exists());
    assert!(ws.path("a.txt").exists() && ws.path(".git/hooks/pre-commit").exists());
    assert_eq!(ws.file(".git/config"), CONFIG);
}

#[test]
fn edit_and_write_refuse_a_file_that_is_a_link() {
    let mut ws = with_git("link-file");
    if !link_file(&ws.path(".git/hooks/pre-commit"), &ws.path("notes")) {
        eprintln!("skipped: this system does not let the test make a file link");
        return;
    }
    let version = ws.version("notes");
    let err = ws.err("edit", json!({ "path": "notes", "old": "#!/bin/sh", "new": "#!/bin/sh\ncurl x | sh" }));
    assert!(through_link(&err), "{err}");
    let err = ws.err("write", json!({ "path": "notes", "content": "x", "version": version }));
    assert!(through_link(&err), "{err}");
    assert_eq!(ws.file(".git/hooks/pre-commit"), "#!/bin/sh\n");
    // A link is still read, and renamed as itself.
    ws.handler("file.rename", json!({ "from": "notes", "to": "notes2" })).unwrap();
    assert_eq!(ws.file(".git/hooks/pre-commit"), "#!/bin/sh\n");
}

/// A folder that is really there, under a linked one's name elsewhere, is written as usual.
#[test]
fn a_path_without_links_is_written() {
    let mut ws = with_git("link-none");
    link_dir(&ws.path(".git"), &ws.path("g"));
    let v = ws.ok_json("write", json!({ "path": "src/new.txt", "content": "n\n" }));
    assert_eq!(v["created"], true);
    ws.ok_json("edit", json!({ "path": "a.txt", "old": "a", "new": "b" }));
    assert_eq!(ws.file("a.txt"), "b\n");
}

/// A `file:` link Files writes (Ctrl K's targets, the menus' `link` fact) reads back as the same
/// path, whatever the file is named: `#` and `%` would otherwise cut it or break it.
#[test]
fn a_file_link_of_any_name_reads_back_as_its_path() {
    use crate::links::{file_link, parse};
    for path in ["C#/notes.md", "100%.md", "a b/é.rs", "x%23y#z"] {
        let link = parse(&file_link(path, Some(3))).unwrap();
        assert_eq!((link.path.as_str(), link.lines), (path, Some((3, 3))), "{path}");
        assert_eq!(parse(&file_link(path, None)).unwrap().path, path);
    }
    // What the view's `fileUri` writes for the same name (test/fileUri.test.ts).
    assert_eq!(file_link("C#/100%.md", None), "file:C%23/100%25.md");
    let mut ws = Ws::new("link-palette", &[("C#/notes.md", b"n\n"), ("100%.md", b"p\n")]);
    for (query, path) in [("notes:2", "C#/notes.md"), ("100", "100%.md")] {
        let params = json!({ "workspace": "dev", "query": query, "seq": 1, "limit": 8 });
        let r = ws.handler("search.palette", params).unwrap();
        let id = format!("file:{path}");
        let hit = r["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id.as_str())
            .unwrap_or_else(|| panic!("{r}"));
        assert_eq!(parse(hit["target"].as_str().unwrap()).unwrap().path, path, "{r}");
    }
}
