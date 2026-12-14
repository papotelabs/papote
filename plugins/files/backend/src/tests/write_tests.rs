//! How a write lands on disk, and what follows a file (review P1): a script keeps its file, and
//! so its executable bit, which the component (WASI, no mode) cannot set again; a creating
//! `write` keeps to the Explorer's names; a write checks the file again just before it; proposals
//! and the unsaved-edits mark follow a rename and end with a delete; a move into itself is caught
//! under any spelling; a line is held in memory up to `LINE_MAX` only.

use super::Ws;
use crate::edit::{self, Planned};
use crate::limits::Limits;
use crate::proposals::Proposals;
use crate::workspace::{LINE_MAX, Workspace, scan, version_of, write_atomic};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// A hard link sees the new content only when the file itself was written, not replaced by a
/// renamed temporary file: what keeps a script's mode where no mode can be set.
#[test]
fn a_script_is_written_in_place_and_keeps_its_file() {
    let dir = super::temp_dir("write-script");
    let script = dir.join("build.sh");
    std::fs::write(&script, "#!/bin/sh\necho a\n").unwrap();
    std::fs::hard_link(&script, dir.join("alias.sh")).unwrap();
    write_atomic(&script, b"#!/bin/sh\necho b\n").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("alias.sh")).unwrap(), "#!/bin/sh\necho b\n");
    // Shorter content leaves no tail of the old.
    write_atomic(&script, b"#!/bin/sh\n").unwrap();
    assert_eq!(std::fs::read_to_string(&script).unwrap(), "#!/bin/sh\n");
    // Any other file is still replaced whole, atomically.
    let text = dir.join("a.txt");
    std::fs::write(&text, "a\n").unwrap();
    std::fs::hard_link(&text, dir.join("b.txt")).unwrap();
    write_atomic(&text, b"z\n").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "a\n");
    assert_eq!(std::fs::read_to_string(&text).unwrap(), "z\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn an_agent_edit_leaves_a_script_executable() {
    use std::os::unix::fs::PermissionsExt;
    let mut ws = Ws::new("write-exec", &[("build.sh", b"#!/bin/sh\necho a\n")]);
    std::fs::set_permissions(ws.path("build.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    ws.ok_json("edit", json!({ "path": "build.sh", "old": "echo a", "new": "echo b" }));
    let mode = std::fs::metadata(ws.path("build.sh")).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111);
}

#[test]
fn a_creating_write_keeps_to_the_explorers_names() {
    let mut ws = Ws::new("write-names", &[]);
    for path in ["nul.txt", "sub/COM1", "notes:x", "x/ends.", "q?.md"] {
        let err = ws.err("write", json!({ "path": path, "content": "x" }));
        assert!(err.contains("nothing was changed"), "{path}: {err}");
    }
    assert_eq!(std::fs::read_dir(&ws.root).unwrap().count(), 0);
    ws.ok_json("write", json!({ "path": "ok/name.txt", "content": "x" }));
}

#[test]
fn a_write_is_refused_when_the_file_changed_after_it_was_read() {
    let ws = Ws::new("write-race", &[("a.txt", b"a\n")]);
    let root = Workspace::new(&ws.root);
    let file = ws.path("a.txt");
    let args = json!({ "path": "a.txt", "old": "a", "new": "b" });
    let r = edit::edit(&root, &Limits::default(), &Args::new(&args), &mut |p: Planned| {
        // Another writer, between Files' read and its write.
        std::fs::write(&file, "theirs\n").unwrap();
        p.commit()
    });
    assert_eq!(r.unwrap_err(), "a.txt changed since your read; nothing was changed: read it again");
    assert_eq!(ws.file("a.txt"), "theirs\n");
}

fn pending(ws: &mut Ws, path: &str) -> usize {
    ws.handler("editor.proposals", json!({ "path": path })).unwrap()["proposals"]
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn proposals_and_the_unsaved_mark_follow_a_rename() {
    let mut ws = Ws::new("write-moved", &[("d/a.txt", b"a\n")]);
    ws.handler("editor.dirty", json!({ "path": "d/a.txt", "dirty": true })).unwrap();
    let v = ws.ok_json("edit", json!({ "path": "d/a.txt", "old": "a", "new": "b" }));
    assert_eq!(v["pending"], true);
    ws.handler("file.rename", json!({ "from": "d", "to": "e" })).unwrap();
    assert_eq!((pending(&mut ws, "d/a.txt"), pending(&mut ws, "e/a.txt")), (0, 1));
    // The tab, closed with Discard under its new name, leaves nothing marked.
    ws.handler("editor.dirty", json!({ "path": "e/a.txt", "dirty": false })).unwrap();
    let v = ws.ok_json("edit", json!({ "path": "e/a.txt", "old": "a", "new": "c" }));
    assert_eq!((v.get("pending"), ws.file("e/a.txt").as_str()), (None, "c\n"));
}

fn proposals_file(dir: &std::path::Path, entries: &[(&str, u64)]) -> std::path::PathBuf {
    let list: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(i, (path, at))| json!({ "id": format!("p{i}"), "path": path, "base": "b", "after": "c", "changes": [], "status": "pending", "at": at }))
        .collect();
    let file = dir.join("proposals.json");
    std::fs::write(&file, json!({ "next": 9, "proposals": list }).to_string()).unwrap();
    file
}

fn count(p: &mut Proposals, path: &str) -> usize {
    p.pending("", &json!({ "path": path })).unwrap()["proposals"].as_array().unwrap().len()
}

#[test]
fn a_delete_ends_its_proposals_and_old_ones_expire() {
    let dir = super::temp_dir("write-gone");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let file = proposals_file(&dir, &[("a.txt", now), ("f/b.txt", now), ("old.txt", now - 8 * 24 * 3600), ("keep.txt", now)]);
    let mut p = Proposals::new(&file);
    assert_eq!((count(&mut p, "old.txt"), count(&mut p, "keep.txt")), (0, 1));
    p.set_dirty("", &json!({ "path": "f/b.txt", "dirty": true })).unwrap();
    p.gone("", "a.txt");
    p.gone("", "f");
    assert_eq!((count(&mut p, "a.txt"), count(&mut p, "f/b.txt"), p.is_dirty("", "f/b.txt")), (0, 0, false));
    // As kept on disk.
    let mut again = Proposals::new(&file);
    assert_eq!(
        (count(&mut again, "a.txt"), count(&mut again, "old.txt"), count(&mut again, "keep.txt")),
        (0, 0, 1)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_move_into_itself_is_caught_under_another_spelling() {
    let mut ws = Ws::new("write-into", &[("A/x.txt", b"x")]);
    // Asked before the move, which creates `a` on a disk that minds case (Linux).
    let ignores_case = ws.path("a").exists();
    let r = ws.handler("file.rename", json!({ "from": "A", "to": "a/b" }));
    if ignores_case {
        // A disk that ignores case: `a` is `A`.
        assert_eq!(r.unwrap_err(), "A cannot be moved into itself");
        assert!(ws.path("A/x.txt").exists());
    } else {
        r.unwrap();
    }
}

#[test]
fn a_line_is_held_up_to_line_max_and_hashed_whole() {
    let dir = super::temp_dir("write-long");
    let file = dir.join("dump.txt");
    let mut body = vec![b'x'; LINE_MAX + 10];
    body.extend_from_slice(b"\nshort\n");
    std::fs::write(&file, &body).unwrap();
    let mut longest = 0;
    let (version, lines) = scan(&file, |_, raw| {
        longest = longest.max(raw.len());
        true
    })
    .unwrap();
    assert_eq!((longest, lines, version), (LINE_MAX, 2, version_of(&body)));
    let _ = std::fs::remove_dir_all(&dir);
}
