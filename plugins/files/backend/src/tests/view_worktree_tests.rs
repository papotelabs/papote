//! The Files tab's handlers at a viewed worktree (wiki: Files plugin › Following a viewed
//! worktree): `folder` (or the editor's `wt.<slug>.` source) roots them at `.papote/work/<slug>`;
//! a slug that is not a worktree answers `worktree-gone`.

use super::{NoRg, Ws};
use crate::root::{is_slug, split_worktree};
use serde_json::{Value, json};

/// A workspace whose `a.txt` differs in the main checkout and in the worktree `fix-x`.
fn workspace(name: &str) -> Ws {
    Ws::new(
        name,
        &[
            ("a.txt", b"main\n"),
            ("only-main.txt", b"m\n"),
            (".papote/work/fix-x/.git", b"gitdir: ../../../.git/worktrees/fix-x\n"),
            (".papote/work/fix-x/a.txt", b"worktree\n"),
            (".papote/work/fix-x/src/b.rs", b"fn b() {}\n"),
            (".papote/work/plain/a.txt", b"no git\n"),
        ],
    )
}

/// A handler at the worktree `fix-x`, through `folder`.
fn at(ws: &mut Ws, method: &str, mut params: Value) -> Result<Value, String> {
    params["folder"] = json!("fix-x");
    ws.handler(method, params)
}

fn names(listing: &Value) -> Vec<String> {
    listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_tree_and_the_info_are_the_worktrees() {
    let mut ws = workspace("vwt-tree");
    let root = at(&mut ws, "tree.list", json!({ "path": "" })).unwrap();
    let mut got = names(&root);
    got.sort();
    assert_eq!(got, ["a.txt", "src"], "{root}");
    let info = at(&mut ws, "file.info", json!({ "path": "src/b.rs" })).unwrap();
    assert_eq!(info["path"], "src/b.rs", "paths stay relative to the root: {info}");
    assert!(at(&mut ws, "file.info", json!({ "path": "only-main.txt" })).is_err());
    // Without a folder, or an empty or null one: the main checkout.
    for folder in [Value::Null, json!("")] {
        assert!(ws.handler("file.info", json!({ "path": "only-main.txt", "folder": folder })).is_ok());
    }
    assert!(ws.handler("file.info", json!({ "path": "a.txt", "folder": 3 })).unwrap_err().contains("folder"));
}

#[test]
fn the_editor_reads_and_saves_in_the_worktree_through_its_source() {
    let mut ws = workspace("vwt-save");
    let opened = ws.handler("wt.sfix_x.editor.open", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(opened["text"], "worktree\n", "{opened}");
    let base = opened["version"].as_str().unwrap().to_owned();
    ws.handler(
        "wt.sfix_x.editor.save",
        json!({ "path": "a.txt", "base": base, "rev": 1, "changes": [{ "from": 0, "to": 8, "insert": "saved" }] }),
    )
    .unwrap();
    assert_eq!(ws.file(".papote/work/fix-x/a.txt"), "saved\n");
    assert_eq!(ws.file("a.txt"), "main\n");
    // `folder` works for the editor's handlers as well.
    let version = at(&mut ws, "editor.version", json!({ "path": "a.txt" })).unwrap();
    assert_ne!(version["version"], json!(base));
}

#[test]
fn rename_and_trash_act_inside_the_worktree() {
    let mut ws = workspace("vwt-rename");
    at(&mut ws, "file.rename", json!({ "from": "a.txt", "to": "c.txt" })).unwrap();
    assert!(ws.path(".papote/work/fix-x/c.txt").exists());
    assert_eq!(ws.file("a.txt"), "main\n");
    // The worktree's own root and its `.git` are refused as the workspace folder's are.
    assert!(at(&mut ws, "file.trash", json!({ "path": "" })).is_err());
    assert!(at(&mut ws, "file.trash", json!({ "path": ".git" })).unwrap_err().contains(".git"));
    assert!(at(&mut ws, "file.rename", json!({ "from": "c.txt", "to": "../../../x.txt" })).is_err());
    assert!(!ws.path("x.txt").exists());
}

#[test]
fn search_and_quick_open_list_the_worktree_only() {
    let mut ws = workspace("vwt-search");
    let found = at(&mut ws, "files.find", json!({ "query": "txt" })).unwrap();
    assert_eq!(found["files"], json!([{ "path": "a.txt" }]), "{found}");
    // The main checkout's list is its own, even right after.
    let main = ws.handler("files.find", json!({ "query": "only" })).unwrap();
    assert_eq!(main["total"], 1, "{main}");
    let counts = at(&mut ws, "search.run", json!({ "query": "worktree" })).unwrap().to_string();
    assert!(counts.contains("a.txt") && !counts.contains(".papote"), "{counts}");
    let lines = at(&mut ws, "search.file", json!({ "path": "a.txt", "query": "main" })).unwrap();
    assert!(!lines.to_string().contains("\"main"), "{lines}");
}

#[test]
fn unsaved_edits_at_the_worktree_hold_the_agents_edit_of_that_file_only() {
    let mut ws = workspace("vwt-dirty");
    at(&mut ws, "editor.dirty", json!({ "path": "a.txt", "dirty": true })).unwrap();
    // The agent in the main checkout writes its own a.txt.
    let main = ws.ok_json("edit", json!({ "path": "a.txt", "old": "main", "new": "agent" }));
    assert!(main.get("pending").is_none(), "{main}");
    assert_eq!(ws.file("a.txt"), "agent\n");
    // The agent in the worktree is held, and the view at the worktree is shown the proposal.
    ws.server.plugin.workspace_host = Some("C:/w".to_owned());
    let args = json!({ "path": "a.txt", "old": "worktree", "new": "agent" });
    let (text, err) = ws.call_in("C:\\w\\.papote\\work\\fix-x", "edit", args, NoRg::default());
    assert!(!err && text.contains("pending"), "{text}");
    assert_eq!(ws.file(".papote/work/fix-x/a.txt"), "worktree\n");
    let held = at(&mut ws, "editor.proposals", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(held["proposals"].as_array().unwrap().len(), 1, "{held}");
    let main = ws.handler("editor.proposals", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(main["proposals"], json!([]));
}

#[test]
fn a_gone_or_hostile_slug_answers_worktree_gone() {
    let mut ws = workspace("vwt-gone");
    for slug in [
        "ended", "plain", "../fix-x", "fix-x/..", "FIX-X", "-fix", "fix-", ".git", "a/b", "a\\b", "..", "",
    ] {
        if slug.is_empty() {
            continue; // Empty is the main checkout.
        }
        let why = ws.handler("tree.list", json!({ "path": "", "folder": slug })).unwrap_err();
        assert!(why.starts_with("worktree-gone"), "{slug}: {why}");
    }
    let why = ws.handler("wt.sended.editor.open", json!({ "path": "a.txt" })).unwrap_err();
    assert!(why.starts_with("worktree-gone"), "{why}");
    // A worktree deleted while viewed.
    std::fs::remove_dir_all(ws.path(".papote/work/fix-x")).unwrap();
    let why = at(&mut ws, "editor.save", json!({ "path": "a.txt" })).unwrap_err();
    assert!(why.starts_with("worktree-gone"), "{why}");
    assert!(!ws.path(".papote/work/fix-x/a.txt").exists());
}

#[cfg(unix)]
#[test]
fn a_worktree_folder_through_a_link_is_gone() {
    let mut ws = workspace("vwt-link");
    std::os::unix::fs::symlink(ws.path(".papote/work/fix-x"), ws.path(".papote/work/linked")).unwrap();
    let why = ws.handler("tree.list", json!({ "path": "", "folder": "linked" })).unwrap_err();
    assert!(why.starts_with("worktree-gone") && why.contains("link"), "{why}");
}

#[test]
fn the_editor_source_names_its_worktree() {
    assert_eq!(split_worktree("wt.sfix_x.editor.open"), ("editor.open", Some("fix-x".to_owned())));
    assert_eq!(split_worktree("wt.s123_fix.editor.open"), ("editor.open", Some("123-fix".to_owned())));
    assert_eq!(split_worktree("editor.open"), ("editor.open", None));
    assert_eq!(split_worktree("wt.editor"), ("wt.editor", None));
    assert_eq!(split_worktree("wt..open"), ("wt..open", None));
    assert!(is_slug("fix-x") && is_slug("a") && is_slug(&"a".repeat(64)));
    assert!(!is_slug(&"a".repeat(65)) && !is_slug("fix_x") && !is_slug("Fix") && !is_slug("-a") && !is_slug("a-"));
}
