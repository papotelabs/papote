//! The tools in a conversation's working folder (`_meta["papote/workingFolder"]`): a worktree
//! inside the workspace folder is the call's root; a folder outside it is refused.

use super::{NoRg, Ws};
use crate::rg::{Programs, RunOutput};
use crate::root::{parse_probe, relative_to, working_root};
use crate::trash::{RestoreError, Trash};
use crate::workspace::Workspace;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

/// The workspace folder's host path the tests give the plugin, as `rg` would name it.
const HOST: &str = "C:\\work\\dev";
/// The conversation's worktree, as the core names it.
const WORKTREE: &str = "C:\\work\\dev\\.papote\\work\\fix";

/// A workspace whose `a.txt` differs in the main checkout and in the worktree `fix`.
fn workspace(name: &str) -> Ws {
    let mut ws = Ws::new(
        name,
        &[
            ("a.txt", b"main\n"),
            (".papote/work/fix/.git", b"gitdir: ../../../.git/worktrees/fix\n"),
            (".papote/work/fix/a.txt", b"worktree\n"),
        ],
    );
    ws.server.plugin.workspace_host = Some(HOST.to_owned());
    ws
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| panic!("not JSON: {text}"))
}

/// A call in the worktree that must succeed, parsed.
fn ok_in(ws: &mut Ws, tool: &str, args: Value) -> Value {
    let (text, err) = ws.call_in(WORKTREE, tool, args, NoRg::default());
    assert!(!err, "{tool} failed: {text}");
    json_of(&text)
}

#[test]
fn read_edit_and_write_act_in_the_worktree_and_leave_the_main_checkout() {
    let mut ws = workspace("wt-rw");
    let (text, err) = ws.call_in(WORKTREE, "read", json!({ "path": "a.txt" }), NoRg::default());
    assert!(!err && text.contains("worktree"), "{text}");

    ok_in(&mut ws, "edit", json!({ "path": "a.txt", "old": "worktree", "new": "changed" }));
    ok_in(&mut ws, "write", json!({ "path": "src/new.txt", "content": "fresh\n" }));
    assert_eq!(ws.file(".papote/work/fix/a.txt"), "changed\n");
    assert_eq!(ws.file(".papote/work/fix/src/new.txt"), "fresh\n");
    assert_eq!(ws.file("a.txt"), "main\n");
    assert!(!ws.path("src").exists());

    // The view, which shows the main checkout, is told which root the file is in.
    let notes = ws.notes();
    assert!(notes.iter().any(|n| n["params"]["data"]["folder"] == ".papote/work/fix"), "{notes:?}");

    // A call without a working folder, or naming the workspace folder, is in the main checkout.
    assert!(ws.call("read", json!({ "path": "a.txt" })).0.contains("main"));
    let (text, err) = ws.call_in(HOST, "read", json!({ "path": "a.txt" }), NoRg::default());
    assert!(!err && text.contains("main"), "{text}");
}

#[test]
fn search_lists_the_worktree_only() {
    let mut ws = workspace("wt-search");
    let found = ok_in(&mut ws, "search", json!({ "query": "e", "lines": true }));
    let text = found.to_string();
    assert!(text.contains("worktree") && !text.contains("main"), "{text}");
    assert!(!text.contains(".papote"), "paths are relative to the worktree: {text}");
}

/// A trash that keeps the guest paths it was given.
#[derive(Clone, Default)]
struct KeptTrash(Rc<RefCell<Vec<String>>>);

impl Trash for KeptTrash {
    fn trash(&mut self, guest: &str) -> Result<Option<String>, String> {
        self.0.borrow_mut().push(guest.to_owned());
        Ok(None)
    }

    fn restore(&mut self, _: &str) -> Result<(), RestoreError> {
        Err(RestoreError::Gone)
    }
}

#[test]
fn delete_trashes_the_worktrees_file() {
    let mut ws = workspace("wt-delete");
    let trash = KeptTrash::default();
    ws.server.plugin.trash = Box::new(trash.clone());
    ok_in(&mut ws, "delete", json!({ "path": "a.txt" }));
    let trashed = trash.0.borrow();
    assert_eq!(trashed.len(), 1);
    assert!(trashed[0].replace('\\', "/").ends_with(".papote/work/fix/a.txt"), "{trashed:?}");
}

#[test]
fn the_guards_hold_inside_the_worktree() {
    let mut ws = workspace("wt-guards");
    for args in [json!({ "path": ".git", "content": "x" }), json!({ "path": "../../../a.txt", "content": "x" })] {
        let (text, err) = ws.call_in(WORKTREE, "write", args, NoRg::default());
        assert!(err, "{text}");
    }
    assert_eq!(ws.file("a.txt"), "main\n");
    assert_eq!(ws.file(".papote/work/fix/.git"), "gitdir: ../../../.git/worktrees/fix\n");
}

#[test]
fn a_folder_outside_the_workspace_is_refused() {
    let mut ws = workspace("wt-outside");
    for folder in ["D:\\elsewhere\\.papote\\work\\fix", "C:\\work\\dev2", "C:\\work\\dev\\..\\x"] {
        let (text, err) = ws.call_in(folder, "write", json!({ "path": "a.txt", "content": "x" }), NoRg::default());
        assert!(err, "{folder}: {text}");
        assert!(text.contains("nothing was read or changed"), "{text}");
    }
    let (text, err) = ws.call_in("C:\\work\\dev\\.papote\\work\\gone", "read", json!({ "path": "a.txt" }), NoRg::default());
    assert!(err && text.contains("not there"), "{text}");
    assert_eq!(ws.file("a.txt"), "main\n");
    assert_eq!(ws.file(".papote/work/fix/a.txt"), "worktree\n");
}

#[test]
fn unsaved_edits_of_the_main_checkout_do_not_hold_the_worktrees_file() {
    let mut ws = workspace("wt-dirty");
    ws.handler("editor.dirty", json!({ "path": "a.txt", "dirty": true })).unwrap();
    let edited = ok_in(&mut ws, "edit", json!({ "path": "a.txt", "old": "worktree", "new": "agent" }));
    assert!(edited.get("pending").is_none(), "{edited}");
    assert_eq!(ws.file(".papote/work/fix/a.txt"), "agent\n");
    // The main checkout's file is still held.
    let held = ws.ok_json("edit", json!({ "path": "a.txt", "old": "main", "new": "agent" }));
    assert_eq!(held["pending"], true);
    assert_eq!(ws.file("a.txt"), "main\n");
}

#[test]
fn a_delete_from_one_root_leaves_the_unsaved_mark_of_another() {
    let dir = std::env::temp_dir().join("papote-files-gone-marks");
    let mut p = crate::proposals::Proposals::new(dir.join("proposals.json"));
    p.set_dirty(".papote/work/fix", &json!({ "path": "a.txt", "dirty": true })).unwrap();
    p.set_dirty("", &json!({ "path": "b.txt", "dirty": true })).unwrap();
    p.gone("", ".papote/work/fix/a.txt");
    p.gone("", "b.txt");
    assert!(p.is_dirty(".papote/work/fix", "a.txt"));
    assert!(!p.is_dirty("", "b.txt"));
}

#[test]
fn the_exact_dirty_owner_comes_before_an_alias_owner() {
    let dir = std::env::temp_dir().join("papote-files-exact-owner");
    let mut p = crate::proposals::Proposals::new(dir.join("proposals.json"));
    p.set_dirty("", &json!({ "path": ".papote/work/fix/a.txt", "dirty": true })).unwrap();
    p.set_dirty(".papote/work/fix", &json!({ "path": "a.txt", "dirty": true })).unwrap();
    let own = (".papote/work/fix".to_owned(), "a.txt".to_owned());
    // Named from the worktree, or from the workspace folder, each root's own mark answers first.
    assert_eq!(p.dirty_in(".papote/work/fix", "a.txt"), Some(own));
    assert_eq!(
        p.dirty_in("", ".papote/work/fix/a.txt"),
        Some(("".to_owned(), ".papote/work/fix/a.txt".to_owned()))
    );
    // With only the other root dirty, the alias still answers.
    p.set_dirty("", &json!({ "path": ".papote/work/fix/a.txt", "dirty": false })).unwrap();
    assert_eq!(
        p.dirty_in("", ".papote/work/fix/a.txt"),
        Some((".papote/work/fix".to_owned(), "a.txt".to_owned()))
    );
}

#[test]
fn a_file_dirty_in_a_root_not_shown_is_not_renamed_or_deleted_from_another() {
    let mut ws = workspace("wt-dirty-rename");
    ws.handler("wt.sfix.editor.dirty", json!({ "path": "a.txt", "dirty": true })).unwrap();
    for from in [".papote/work/fix/a.txt", ".papote/work/fix"] {
        let why = ws.handler("file.rename", json!({ "from": from, "to": "moved" })).unwrap_err();
        assert!(why.contains("unsaved edits"), "{why}");
        let why = ws.handler("file.trash", json!({ "path": from })).unwrap_err();
        assert!(why.contains("unsaved edits"), "{why}");
    }
    assert_eq!(ws.file(".papote/work/fix/a.txt"), "worktree\n");
    // The mark stays: the agent's edit there is still held.
    let held = ws.ok_json("edit", json!({ "path": ".papote/work/fix/a.txt", "old": "worktree", "new": "agent" }));
    assert_eq!(held["pending"], true, "{held}");
    // A clean file still is.
    ws.handler("file.rename", json!({ "from": "a.txt", "to": "b.txt" })).unwrap();
    assert_eq!(ws.file("b.txt"), "main\n");
}

#[test]
fn a_worktree_file_dirty_in_its_editor_is_held_when_named_from_the_workspace_folder() {
    let mut ws = workspace("wt-dirty-id");
    ws.handler("wt.sfix.editor.dirty", json!({ "path": "a.txt", "dirty": true })).unwrap();
    let held = ws.ok_json("edit", json!({ "path": ".papote/work/fix/a.txt", "old": "worktree", "new": "agent" }));
    assert_eq!(held["pending"], true, "{held}");
    assert_eq!(ws.file(".papote/work/fix/a.txt"), "worktree\n");
    // The proposal is the worktree editor's, under its own path, and the view is told so.
    let listed = ws.handler("wt.sfix.editor.proposals", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(listed["proposals"].as_array().map(Vec::len), Some(1), "{listed}");
    let notes = ws.notes();
    assert!(
        notes
            .iter()
            .any(|n| n["params"]["data"] == json!({ "path": "a.txt", "folder": ".papote/work/fix" })),
        "{notes:?}"
    );
    // The workspace folder's own a.txt is another file.
    let (text, err) = ws.call_in(HOST, "edit", json!({ "path": "a.txt", "old": "main", "new": "agent" }), NoRg::default());
    assert!(!err && !text.contains("pending"), "{text}");
}

/// `rg` failing on the probe's missing name, as on Windows.
struct ProbeRg;

impl Programs for ProbeRg {
    fn run(&mut self, _: &Path, _: &str, args: &[String], _: Option<u32>) -> Result<RunOutput, String> {
        let named = args.last().unwrap().replace("${workspace}", HOST);
        Ok(RunOutput {
            exit_code: Some(2),
            stderr: format!("rg: {named}: IO error for operation on {named}: The system cannot find the file specified. (os error 2)\n").into_bytes(),
            ..RunOutput::default()
        })
    }
}

#[test]
fn the_workspace_host_path_is_learnt_from_rg() {
    let mut ws = workspace("wt-probe");
    ws.server.plugin.workspace_host = None;
    let (text, err) = ws.call_in(WORKTREE, "read", json!({ "path": "a.txt" }), ProbeRg);
    assert!(!err && text.contains("worktree"), "{text}");
    assert_eq!(ws.server.plugin.workspace_host, Some("C:/work/dev".to_owned()));
}

#[test]
fn without_rg_a_worktree_is_refused_and_the_workspace_folder_still_works() {
    let mut ws = workspace("wt-norg");
    ws.server.plugin.workspace_host = None;
    let (text, err) = ws.call_in(WORKTREE, "write", json!({ "path": "a.txt", "content": "x" }), NoRg::default());
    assert!(err && text.contains("rg"), "{text}");
    let (text, err) = ws.call_in(HOST, "read", json!({ "path": "a.txt" }), NoRg::default());
    assert!(!err && text.contains("main"), "{text}");
    assert_eq!(ws.file(".papote/work/fix/a.txt"), "worktree\n");
    assert_eq!(ws.server.plugin.workspace_host, None);
    // rg works again: the next call learns the path, rather than repeating the first failure.
    let (text, err) = ws.call_in(WORKTREE, "read", json!({ "path": "a.txt" }), ProbeRg);
    assert!(!err && text.contains("worktree"), "{text}");
}

#[test]
fn the_probe_names_the_workspace_folder() {
    let marker = "papote-files-workspace-probe";
    assert_eq!(
        parse_probe(&format!("rg: C:\\ws dir/{marker}: IO error … (os error 2)")),
        Some("C:/ws dir".into())
    );
    assert_eq!(
        parse_probe(&format!("rg: /home/a: b/{marker}: No such file or directory (os error 2)")),
        Some("/home/a: b".into())
    );
    assert_eq!(parse_probe(&format!("rg: ${{workspace}}/{marker}: not found")), None);
    assert_eq!(parse_probe("rg: something else"), None);
}

#[test]
fn host_paths_compare_by_folder() {
    assert_eq!(relative_to("c:\\Work\\Dev\\.papote\\work\\x\\", "C:/work/dev"), Some(".papote/work/x".into()));
    assert_eq!(relative_to("C:\\work\\dev", "C:\\work\\dev\\"), Some(String::new()));
    assert_eq!(relative_to("C:\\work\\devx", "C:\\work\\dev"), None);
    assert_eq!(relative_to("/home/A/ws/x", "/home/a/ws"), None);
    assert_eq!(relative_to("/ws/../etc", "/ws"), None);
}

#[test]
fn a_root_is_checked_as_a_change_is() {
    let ws = workspace("wt-root");
    let main = Workspace::new(&ws.root);
    let git = |meta: &str| working_root(&main, Ok("/w"), Some(meta)).err().unwrap();
    std::fs::create_dir_all(ws.path(".git/hooks")).unwrap();
    assert!(git("/w/.git/hooks").contains(".git"));
    assert!(git("/w/a.txt").contains("not there"));
    let root = working_root(&main, Ok("/w"), Some("/w/.papote/work/fix")).unwrap();
    assert_eq!(
        (root.folder.as_str(), root.root.as_path()),
        (".papote/work/fix", ws.path(".papote/work/fix").as_path())
    );
    assert_eq!(working_root(&main, Ok("/w"), None).unwrap().folder, "");
}

#[cfg(unix)]
#[test]
fn a_root_through_a_link_is_refused() {
    let ws = workspace("wt-link");
    std::os::unix::fs::symlink(ws.path(".papote/work/fix"), ws.path("linked")).unwrap();
    let main = Workspace::new(&ws.root);
    let why = working_root(&main, Ok("/w"), Some("/w/linked")).err().unwrap();
    assert!(why.contains("link"), "{why}");
}
