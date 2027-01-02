//! The folder a view looks at, through the protocol on real temporary repositories (wiki: Git
//! plugin › Worktrees › The worktree selector): the `worktrees` list, the view handlers reading a
//! conversation's worktree from `folder`, `worktree-gone` for any slug git does not list there,
//! the branch writes refused in a worktree, and stage and commit allowed.

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::finish_tests::{PATH, lab, worktree};
use super::{TempDir, handler, plugin, sh, write};

const SLUG: &str = "fix";

fn listed<'a>(answer: &'a Value, slug: &str) -> &'a Value {
    answer["worktrees"].as_array().unwrap().iter().find(|w| w["slug"] == slug).unwrap_or_else(|| panic!("no {slug} in {answer}"))
}

#[test]
fn worktrees_lists_the_main_checkout_and_each_conversations_worktree() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    commit(&wt, "b.txt", "bee\n", "Add bee");
    commit(&wt, "c.txt", "sea\n", "Add sea");
    write(&wt, "a.txt", "changed\n");
    write(&wt, "new.txt", "new\n");
    let answer = handler(&mut p, "worktrees", json!({})).unwrap();
    assert_eq!(answer["state"], "ok");
    assert_eq!((answer["main"]["branch"].as_str(), answer["main"]["detached"].as_bool()), (Some("main"), Some(false)));
    assert_eq!(answer["total"], 1);
    let row = listed(&answer, SLUG);
    assert_eq!(row["path"], PATH);
    assert_eq!((row["title"].as_str(), row["conversation"].as_str(), row["branch"].as_str()), (Some("Fix"), Some("c_1"), Some("papote/fix")));
    assert_eq!((row["ahead"].as_u64(), row["changed"].as_u64(), row["gone"].as_bool()), (Some(2), Some(2), Some(false)));
}

#[test]
fn worktrees_lists_others_by_folder_says_gone_ones_and_keeps_to_the_limit() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    // A worktree made by hand inside the workspace folder: listed by its folder, not viewable.
    sh(&lab.ws(), &["worktree", "add", "-q", "-b", "side", "hand"]);
    // One outside the workspace folder is outside the grant: not listed.
    let outside = lab.path().join("outside");
    sh(&lab.ws(), &["worktree", "add", "-q", "-b", "far", outside.to_str().unwrap()]);
    let answer = handler(&mut p, "worktrees", json!({})).unwrap();
    assert_eq!(answer["total"], 2, "{answer}");
    let hand = answer["worktrees"].as_array().unwrap().iter().find(|w| w["path"] == "hand").unwrap();
    assert_eq!((hand["slug"].is_null(), hand["papote"].as_bool(), hand["branch"].as_str()), (true, Some(false), Some("side")));
    // The folder deleted under git: listed as gone, without counts.
    std::fs::remove_dir_all(&wt).unwrap();
    let answer = handler(&mut p, "worktrees", json!({})).unwrap();
    let row = listed(&answer, SLUG);
    assert_eq!((row["gone"].as_bool(), row["ahead"].is_null(), row["changed"].is_null()), (Some(true), true, true));
    // Pruned: git forgets it, the record still names it.
    sh(&lab.ws(), &["worktree", "prune"]);
    let answer = handler(&mut p, "worktrees", json!({})).unwrap();
    assert_eq!((listed(&answer, SLUG)["gone"].as_bool(), listed(&answer, SLUG)["title"].as_str()), (Some(true), Some("Fix")));
    let message = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": [], "settings": { "worktreesListed": 1 } } });
    p.handle(&message.to_string());
    let answer = handler(&mut p, "worktrees", json!({ "folder": "fix" })).unwrap();
    assert_eq!((answer["worktrees"].as_array().unwrap().len(), answer["total"].as_u64()), (1, Some(2)));
}

#[test]
fn worktrees_reads_only_the_one_named_when_asked() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    let other = handler(&mut p, "worktree.create", json!({ "conversation": "c_2", "title": "Other", "workspaceFolder": "x" })).unwrap();
    sh(&lab.ws(), &["worktree", "add", "-q", "-b", "side", "hand"]);
    write(&wt, "new.txt", "new\n");
    assert_eq!(handler(&mut p, "worktrees", json!({})).unwrap()["total"], 3);
    // The chip and the Git tab name the worktree looked at: its row alone, with its counts.
    let answer = handler(&mut p, "worktrees", json!({ "only": SLUG })).unwrap();
    assert_eq!((answer["state"].as_str(), answer["main"]["branch"].as_str(), answer["total"].as_u64()), (Some("ok"), Some("main"), Some(1)), "{answer}");
    let row = listed(&answer, SLUG);
    assert_eq!((row["title"].as_str(), row["changed"].as_u64(), row["gone"].as_bool()), (Some("Fix"), Some(1), Some(false)));
    // `folder` stays the folder looked at, never the list's filter.
    let slug = other["path"].as_str().unwrap().rsplit('/').next().unwrap();
    let answer = handler(&mut p, "worktrees", json!({ "only": slug, "folder": SLUG })).unwrap();
    assert_eq!(answer["worktrees"].as_array().unwrap().iter().map(|w| w["title"].as_str()).collect::<Vec<_>>(), [Some("Other")]);
    // A record whose worktree git forgot: that row, gone.
    std::fs::remove_dir_all(&wt).unwrap();
    sh(&lab.ws(), &["worktree", "prune"]);
    let answer = handler(&mut p, "worktrees", json!({ "only": SLUG })).unwrap();
    assert_eq!((listed(&answer, SLUG)["gone"].as_bool(), answer["total"].as_u64()), (Some(true), Some(1)));
    assert_eq!(handler(&mut p, "worktrees", json!({ "only": "none-such" })).unwrap()["total"], 0);
    assert!(handler(&mut p, "worktrees", json!({ "only": "../hand" })).unwrap_err().contains("only must be"));
}

#[test]
fn the_view_handlers_read_the_worktree_folder_names() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    write(&wt, "only-there.txt", "x\n");
    write(&lab.ws(), "only-main.txt", "y\n");
    let paths = |answer: &Value| answer.to_string();
    let there = handler(&mut p, "changes", json!({ "folder": SLUG })).unwrap();
    assert!(paths(&there).contains("only-there.txt") && !paths(&there).contains("only-main.txt"), "{there}");
    let main = handler(&mut p, "changes", json!({ "folder": null })).unwrap();
    assert!(paths(&main).contains("only-main.txt") && !paths(&main).contains("only-there.txt"), "{main}");
    // The rail's badge counts the folder it names, not the main checkout's changes.
    write(&lab.ws(), "also-main.txt", "z\n");
    assert_eq!(handler(&mut p, "badge", json!({ "pane": "changes", "folder": SLUG })).unwrap()["text"], "1");
    assert_eq!(handler(&mut p, "badge", json!({ "pane": "changes" })).unwrap()["text"], "2");
    let branches = handler(&mut p, "branches", json!({ "folder": SLUG })).unwrap();
    assert_eq!(branches["branch"], "papote/fix");
    commit(&wt, "b.txt", "bee\n", "Add bee");
    let history = handler(&mut p, "history", json!({ "skip": 0, "folder": SLUG })).unwrap();
    assert!(history.to_string().contains("Add bee"), "{history}");
    let blame = handler(&mut p, "blame", json!({ "path": "b.txt", "folder": SLUG })).unwrap();
    assert!(blame.to_string().contains("Add bee"), "{blame}");
    // A file only the worktree has: the main checkout has no blame of it.
    assert!(handler(&mut p, "blame", json!({ "path": "b.txt" })).map(|b| !b.to_string().contains("Add bee")).unwrap_or(true));
    let side = handler(&mut p, "side.open", json!({ "path": "only-there.txt", "ref": "worktree", "folder": SLUG })).unwrap();
    assert!(side.to_string().contains("x"), "{side}");
}

#[test]
fn any_slug_git_does_not_list_there_is_gone() {
    let lab = lab();
    let mut p = plugin(&lab);
    worktree(&mut p, &lab);
    for folder in ["nope", "../..", "Fix", "-x", "a/b", "con"] {
        let answer = handler(&mut p, "changes", json!({ "folder": folder })).unwrap();
        assert_eq!(answer["state"], "worktree-gone", "{folder}: {answer}");
        assert_eq!(handler(&mut p, "branches", json!({ "folder": folder })).unwrap()["state"], "worktree-gone");
        let write = handler(&mut p, "stage", json!({ "all": true, "folder": folder })).unwrap();
        assert_eq!(write["reason"], "worktree-gone");
        assert!(handler(&mut p, "history", json!({ "skip": 0, "folder": folder })).unwrap_err().contains(".papote/work/"));
    }
    // A folder that is no worktree git lists, though it is where one would be.
    std::fs::create_dir_all(lab.ws().join(".papote/work/stray")).unwrap();
    assert_eq!(handler(&mut p, "changes", json!({ "folder": "stray" })).unwrap()["state"], "worktree-gone");
    assert!(handler(&mut p, "changes", json!({ "folder": 3 })).unwrap_err().contains("folder"));
}

#[test]
fn branch_writes_are_refused_in_a_worktree_and_fetch_is_not() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    for (method, params) in [
        ("branch.switch", json!({ "branch": "main", "folder": SLUG })),
        ("branch.create", json!({ "name": "other", "folder": SLUG })),
        ("branch.track", json!({ "ref": "origin/x", "folder": SLUG })),
    ] {
        let answer = handler(&mut p, method, params).unwrap();
        assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some("worktree")), "{method}: {answer}");
    }
    assert_eq!(sh(&wt, &["branch", "--show-current"]), "papote/fix");
    assert!(sh(&lab.ws(), &["branch", "--list", "other"]).is_empty());
    // Fetch is the repository's: with no remote it says so, rather than the worktree's refusal.
    assert_eq!(handler(&mut p, "fetch", json!({ "folder": SLUG })).unwrap()["reason"], "no-remote");
}

#[test]
fn stage_and_commit_work_in_a_worktree_and_tell_its_views() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    write(&wt, "b.txt", "bee\n");
    let staged = handler(&mut p, "stage", json!({ "paths": ["b.txt"], "folder": SLUG })).unwrap();
    assert_eq!(staged["ok"], true, "{staged}");
    let notice = p.outbox().messages().iter().rev().find(|m| m.contains("\"name\":\"changes\"")).unwrap().clone();
    assert!(notice.contains("\"folder\":\"fix\""), "{notice}");
    let committed = handler(&mut p, "commit", json!({ "message": "Add bee", "folder": SLUG })).unwrap();
    assert_eq!(committed["ok"], true, "{committed}");
    assert_eq!(committed["list"]["branch"], "papote/fix");
    assert_eq!(sh(&wt, &["log", "-1", "--format=%s"]), "Add bee");
    // The main checkout did not move.
    assert_eq!(sh(&lab.ws(), &["log", "-1", "--format=%s"]), "First");
    write(&lab.ws(), "main.txt", "m\n");
    assert_eq!(handler(&mut p, "stage", json!({ "all": true })).unwrap()["ok"], true);
    let last = p.outbox().messages().iter().rev().find(|m| m.contains("\"name\":\"changes\"")).unwrap().clone();
    assert!(last.contains("\"folder\":null"), "{last}");
}

#[test]
fn a_repository_git_cannot_read_is_said_before_the_folder() {
    let lab = TempDir::new();
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "changes", json!({ "folder": SLUG })).unwrap()["state"], "not-repository");
    assert_eq!(handler(&mut p, "worktrees", json!({})).unwrap()["state"], "not-repository");
}
