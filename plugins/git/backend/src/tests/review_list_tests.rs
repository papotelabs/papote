//! A review's list of files at its edges, through the protocol on real temporary repositories, for
//! the Review screen (`review.open`) and the agent's `git.show_changes`: git's own lists cut at the
//! runner's cap, the file an address names past `maxStatusFiles`, and a tag with the base branch's
//! name.

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::branch_tests::commit;
use super::finish_tests::{lab, worktree};
use super::review_worktree_tests::edit_record;
use super::show_tool_tests::show;
use super::{NativeHost, Rig, TempDir, handler, plugin, sh, write};
use crate::plugin::GitPlugin;

/// A plugin whose runner cuts the output of the git run that has `flag` at `keep` bytes.
pub fn cutting(lab: &TempDir, flag: &'static str, keep: usize) -> Rig {
    let mut host = NativeHost::new(lab);
    host.cut = Some((flag, keep));
    Server::new(GitPlugin::new(Box::new(host)))
}

fn paths(answer: &Value) -> Vec<&str> {
    answer["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect()
}

fn open(p: &mut Rig, source: &Value) -> Value {
    handler(p, "review.open", json!({ "source": source })).unwrap()
}

fn open_on(p: &mut Rig, source: &Value, path: &str) -> Value {
    handler(p, "review.open", json!({ "source": source, "path": path })).unwrap()
}

/// The main checkout with two tracked files changed (`a.txt`, `z.txt`) and two untracked (`m.txt`, `n.txt`).
fn changed() -> TempDir {
    let lab = lab();
    let ws = lab.ws();
    commit(&ws, "z.txt", "z\n", "Add z");
    write(&ws, "a.txt", "one\n2\nthree\n");
    write(&ws, "z.txt", "zz\n");
    write(&ws, "m.txt", "m\n");
    write(&ws, "n.txt", "n\n");
    lab
}

/// Commits everything `changed` left on a new branch `topic`; answers the pair's source.
fn on_topic(lab: &TempDir) -> Value {
    sh(&lab.ws(), &["checkout", "-q", "-b", "topic"]);
    sh(&lab.ws(), &["add", "-A"]);
    sh(&lab.ws(), &["commit", "-q", "-m", "Topic"]);
    json!({ "kind": "branches", "base": "main", "head": "topic" })
}

#[test]
fn a_list_git_cut_says_so_and_drops_the_record_it_ends_in() {
    let lab = changed();
    let folder = json!({ "kind": "folder", "base": "HEAD" });
    let whole = open(&mut plugin(&lab), &folder);
    assert_eq!((paths(&whole), &whole["more"], &whole["total"]), (vec!["a.txt", "z.txt", "m.txt", "n.txt"], &json!(false), &json!(4)), "{whole}");

    // Each of git's three lists, cut inside its second record: `M NUL a.txt NUL M NUL z`, `1 1 a.txt NUL 1 1`, `m.txt NUL n.`.
    for (flag, keep, left) in [
        ("--name-status", 11, vec!["a.txt", "m.txt", "n.txt"]),
        ("--numstat", 13, vec!["a.txt", "z.txt", "m.txt", "n.txt"]),
        ("ls-files", 8, vec!["a.txt", "z.txt", "m.txt"]),
    ] {
        let cut = open(&mut cutting(&lab, flag, keep), &folder);
        assert_eq!((paths(&cut), &cut["more"], &cut["state"]), (left, &json!(true), &json!("ok")), "{flag}: {cut}");
    }

    // The agent's tool: a path the cut list lacks cannot be checked, never refused as unchanged, and the card says the counts are cut.
    let mut p = cutting(&lab, "--name-status", 11);
    let refused = show(&mut p, json!({ "path": "z.txt" }), None).unwrap_err();
    assert!(refused.starts_with("z.txt could not be checked: git's list of the changed files was cut"), "{refused}");
    let (answer, card) = show(&mut p, json!({ "path": "a.txt" }), None).unwrap();
    assert_eq!((&answer["files"], &card["data"]["cut"], &card["data"]["path"]), (&json!(3), &json!(true), &json!("a.txt")), "{answer}");
    let (_, card) = show(&mut plugin(&lab), json!({ "path": "z.txt" }), None).unwrap();
    assert_eq!(card["data"]["cut"], false);

    // Two branches: the same, through `compare`'s lists.
    let pair = on_topic(&lab);
    let cut = open(&mut cutting(&lab, "--name-status", 11), &pair);
    assert_eq!((paths(&cut), &cut["more"]), (vec!["a.txt"], &json!(true)), "{cut}");
    assert_eq!(open(&mut plugin(&lab), &pair)["more"], false);
}

#[test]
fn the_file_an_address_names_stays_in_a_list_past_the_limit() {
    let lab = changed();
    let mut p = plugin(&lab);
    p.plugin.limits.max_status_files = 2;
    let folder = json!({ "kind": "folder", "base": "HEAD" });
    let facts = |answer: &Value| (answer["total"].clone(), answer["listed"].clone(), answer["truncated"].clone());
    let capped = open(&mut p, &folder);
    assert_eq!((paths(&capped), facts(&capped)), (vec!["a.txt", "z.txt"], (json!(4), json!(2), json!(true))), "{capped}");

    // An untracked file past the limit takes the last row, with its state; the counts stay the whole list's.
    let kept = open_on(&mut p, &folder, "n.txt");
    assert_eq!((paths(&kept), facts(&kept)), (vec!["a.txt", "n.txt"], (json!(4), json!(2), json!(true))), "{kept}");
    assert_eq!((&kept["files"][1]["review"], &kept["files"][1]["untracked"]), (&json!("unreviewed"), &json!(true)), "{kept}");
    assert_eq!(kept["counts"], json!({ "unreviewed": 2, "reviewed": 0, "modified": 0 }));
    // A file within the limit and one the change lacks leave the list as it was; a path out of the repository is refused.
    assert_eq!(paths(&open_on(&mut p, &folder, "a.txt")), ["a.txt", "z.txt"]);
    assert_eq!(paths(&open_on(&mut p, &folder, "ghost.txt")), ["a.txt", "z.txt"]);
    assert!(handler(&mut p, "review.open", json!({ "source": folder, "path": "../x.txt" })).is_err());

    // Two branches: the same, through `compare`'s list.
    let pair = on_topic(&lab);
    assert_eq!(paths(&open(&mut p, &pair)), ["a.txt", "m.txt"]);
    let kept = open_on(&mut p, &pair, "z.txt");
    assert_eq!((paths(&kept), facts(&kept)), (vec!["a.txt", "z.txt"], (json!(4), json!(2), json!(true))), "{kept}");
}

#[test]
fn a_branch_wins_over_an_older_tag_of_its_name() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    // A tag named `main` stays on the first commit; the branch moves on, and the worktree's branch starts from there.
    sh(&ws, &["tag", "main"]);
    commit(&ws, "c.txt", "c\n", "Main moves on");
    let tip = sh(&ws, &["rev-parse", "refs/heads/main"]);
    assert_ne!(tip, sh(&ws, &["rev-parse", "refs/tags/main"]));
    sh(&wt, &["merge", "-q", "--ff-only", "refs/heads/main"]);
    commit(&wt, "b.txt", "b\n", "Add b");

    // Compared with the tag, the change would hold main's own c.txt too.
    let source = json!({ "kind": "branches", "base": "main", "head": "papote/fix", "uncommitted": true, "folder": "fix" });
    let check = |p: &mut Rig, why: &str| {
        let (answer, card) = show(p, json!({}), Some(&wt)).unwrap();
        assert_eq!((&answer["base"], &answer["files"]), (&json!("main"), &json!(1)), "{why}: {answer}");
        assert!(answer["compared"].as_str().unwrap().contains("against main,"), "{why}: {answer}");
        assert_eq!(card["data"]["route"]["query"]["base"], "main", "{why}");
        let opened = open(p, &source);
        assert_eq!((paths(&opened), &opened["base"]["ref"]), (vec!["b.txt"], &json!("main")), "{why}: {opened}");
        assert_eq!((&opened["base"]["commit"], &opened["mergeBase"]), (&json!(tip), &json!(tip)), "{why}: {opened}");
        let file = handler(p, "review.file", json!({ "source": source, "path": "b.txt" })).unwrap();
        assert_eq!(file["base"], json!(tip), "{why}: {file}");
    };
    check(&mut p, "the branch the worktree's record says it started from");
    edit_record(&lab, |entry| {
        let entry = entry.as_object_mut().unwrap();
        entry.remove("baseBranch");
        entry.remove("base");
    });
    check(&mut p, "the first of main, master, develop and dev");
    sh(&ws, &["update-ref", "refs/remotes/origin/main", "refs/heads/main"]);
    sh(&ws, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
    check(&mut p, "the branch origin names as its default");

    // The main checkout's own folder review shows the branch's commit as its base.
    let folder = open(&mut p, &json!({ "kind": "folder", "base": "main" }));
    assert_eq!((&folder["base"]["commit"], &folder["mergeBase"]), (&json!(tip), &json!(tip)), "{folder}");

    // A tag no branch is named as still resolves, and the tag itself by its full name.
    sh(&ws, &["tag", "v1", "refs/tags/main"]);
    for base in ["v1", "refs/tags/main"] {
        let (answer, _) = show(&mut p, json!({ "base": base }), Some(&wt)).unwrap();
        assert_eq!((&answer["base"], &answer["files"]), (&json!(base), &json!(2)), "{answer}");
    }
}
