//! What `git.show_changes` says must hold wherever and however the person then reads it, through
//! the protocol on real temporary repositories: two sides named from a worktree mean the same
//! commits in any folder, counts that are not whole are said to be a minimum, and the file to open
//! is one the Review screen's address can carry.

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::finish_tests::lab;
use super::review_list_tests::cutting;
use super::show_tool_tests::{both, show};
use super::{Rig, handler, plugin, sh, write};

/// The two sides `arguments` show from the worktree `wt`: the answer's, which the card's data and
/// its route must name too, with no folder in the route.
fn sides(p: &mut Rig, wt: &std::path::Path, arguments: Value) -> (String, String) {
    let (answer, card) = show(p, arguments.clone(), Some(wt)).unwrap();
    let pair = |from: &Value| (from["base"].as_str().unwrap().to_owned(), from["head"].as_str().unwrap().to_owned());
    assert_eq!(answer["card"], true, "{arguments}: {answer}");
    let query = &card["data"]["route"]["query"];
    assert_eq!((pair(&card["data"]), pair(query)), (pair(&answer), pair(&answer)), "{arguments}: {card}");
    assert!(query.get("folder").is_none() && query.get("uncommitted").is_none(), "{arguments}: {query}");
    pair(&answer)
}

fn named(base: &str, head: &str) -> (String, String) {
    (base.to_owned(), head.to_owned())
}

#[test]
fn two_sides_named_from_a_worktree_mean_the_same_commits_in_any_folder() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);
    commit(&ws, "c.txt", "c\n", "Main moves on");
    let tip = sh(&wt, &["rev-parse", "HEAD"]);
    assert_ne!(tip, sh(&ws, &["rev-parse", "HEAD"]));

    // HEAD is the worktree's: the address names no folder, so it names the branch checked out there.
    assert_eq!(sides(&mut p, &wt, json!({ "base": "main", "head": "HEAD" })), named("main", "papote/fix"));
    assert_eq!(sides(&mut p, &wt, json!({ "base": "HEAD", "head": "main" })), named("papote/fix", "main"));
    let (answer, _) = show(&mut p, json!({ "base": "main", "head": "HEAD" }), Some(&wt)).unwrap();
    assert_eq!((&answer["files"], &answer["compared"]), (&json!(1), &json!("papote/fix against main")), "{answer}");
    // The review the address opens, read in the main checkout, lists what the card counted.
    let opened = handler(&mut p, "review.open", json!({ "source": { "kind": "branches", "base": "main", "head": "papote/fix" } })).unwrap();
    assert_eq!((&opened["total"], &opened["files"][0]["path"]), (&json!(1), &json!("b.txt")), "{opened}");

    // On no branch: its commit, in full.
    sh(&wt, &["checkout", "-q", "--detach"]);
    assert_eq!(sides(&mut p, &wt, json!({ "base": "main", "head": "HEAD" })), named("main", &tip));
    sh(&wt, &["checkout", "-q", "papote/fix"]);

    // A name only this worktree has, and a hash cut short: the full hash it names there.
    commit(&wt, "d.txt", "d\n", "Add d");
    let dropped = sh(&wt, &["rev-parse", "HEAD"]);
    sh(&wt, &["reset", "-q", "--hard", "HEAD^"]);
    assert_eq!(sh(&wt, &["rev-parse", "ORIG_HEAD"]), dropped);
    assert_eq!(sides(&mut p, &wt, json!({ "base": "main", "head": "ORIG_HEAD" })), named("main", &dropped));
    assert_eq!(sides(&mut p, &wt, json!({ "base": "ORIG_HEAD", "head": "main" })), named(&dropped, "main"));
    assert_eq!(sides(&mut p, &wt, json!({ "base": "main", "head": &tip[..10] })), named("main", &tip));

    // A branch, a tag, a remote-tracking branch (by its own name, and as the one remote's branch of
    // that name) and a full hash mean the same everywhere: they stay as they were named.
    sh(&ws, &["tag", "v1", "papote/fix"]);
    sh(&ws, &["update-ref", "refs/remotes/origin/topic", "papote/fix"]);
    for head in ["papote/fix", "v1", "origin/topic", "topic", "refs/heads/papote/fix", "refs/tags/v1", "refs/remotes/origin/topic", tip.as_str()] {
        assert_eq!(sides(&mut p, &wt, json!({ "base": "main", "head": head })), named("main", head));
    }

    // Without a head the address names the worktree, where HEAD is read: it stays.
    let (answer, card) = show(&mut p, json!({ "base": "HEAD" }), Some(&wt)).unwrap();
    assert_eq!((&answer["base"], &card["data"]["route"]["query"]["folder"]), (&json!("HEAD"), &json!("fix")), "{answer}");
}

#[test]
fn counts_that_are_not_whole_are_said_to_be_a_minimum() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    both(&mut p, &lab);
    let folder = json!({ "source": { "kind": "folder", "base": "HEAD" } });

    // Every line counted: exact, and said as such.
    let (answer, card) = show(&mut p, json!({}), None).unwrap();
    assert_eq!((&answer["cut"], &answer["uncounted"], &card["data"]["cut"], &card["data"]["uncounted"]), (&json!(false), &json!(0), &json!(false), &json!(0)));
    assert!(!answer["message"].as_str().unwrap().contains("minimum") && !card["fallback"].as_str().unwrap().contains("minimum"), "{answer}");
    assert_eq!(handler(&mut p, "review.open", folder.clone()).unwrap()["uncounted"], 0);

    // An untracked file above the size read: its lines are not in the total, and that is said. A binary one has no lines to count.
    p.plugin.limits.max_diff_bytes = 8;
    write(&ws, "big.txt", "1\n2\n3\n4\n5\n");
    std::fs::write(ws.join("pic.bin"), [1u8, 0, 2]).unwrap();
    let opened = handler(&mut p, "review.open", folder).unwrap();
    assert_eq!((&opened["total"], &opened["added"], &opened["uncounted"]), (&json!(4), &json!(2), &json!(1)), "{opened}");
    let (answer, card) = show(&mut p, json!({}), None).unwrap();
    assert_eq!((&answer["files"], &answer["added"], &answer["removed"]), (&json!(4), &json!(2), &json!(1)), "{answer}");
    assert_eq!((&answer["cut"], &answer["uncounted"], &card["data"]["cut"], &card["data"]["uncounted"]), (&json!(false), &json!(1), &json!(false), &json!(1)));
    let said = "The counts are a minimum: the lines of 1 untracked file were not counted (too large, or not readable).";
    assert!(answer["message"].as_str().unwrap().ends_with(said), "{answer}");
    assert_eq!(
        card["fallback"],
        format!("Changes to see: the uncommitted changes of the main checkout (4 files changed, +2 −1). {said} Open the Git tab's Review pane to read them.")
    );

    // Git's own list cut: there are more files than were counted.
    let (answer, card) = show(&mut cutting(&lab, "ls-files", 10), json!({}), None).unwrap();
    assert_eq!((&answer["cut"], &card["data"]["cut"]), (&json!(true), &json!(true)), "{answer}");
    let said = "The counts are a minimum: git's list of the changed files was cut, so more files changed.";
    assert!(answer["message"].as_str().unwrap().ends_with(said) && card["fallback"].as_str().unwrap().contains(said), "{answer}");

    // Two commits compared: git counts every line itself.
    sh(&ws, &["checkout", "-q", "-b", "topic"]);
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Topic"]);
    let (answer, _) = show(&mut p, json!({ "base": "main", "head": "topic" }), None).unwrap();
    assert_eq!((&answer["files"], &answer["added"], &answer["cut"], &answer["uncounted"]), (&json!(4), &json!(7), &json!(false), &json!(0)), "{answer}");
}

#[test]
fn a_file_the_address_cannot_carry_is_refused_as_the_one_to_open() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    // A file whose name holds a tab, committed on a branch without ever being written: Windows has no
    // such file name, and git there takes one into the index only with `core.protectNTFS` off.
    let blob = sh(&ws, &["rev-parse", "HEAD:a.txt"]);
    sh(&ws, &["-c", "core.protectNTFS=false", "update-index", "--add", "--cacheinfo", &format!("100644,{blob},docs/a\tb.txt")]);
    let tree = sh(&ws, &["write-tree"]);
    let made = sh(&ws, &["commit-tree", &tree, "-p", "HEAD", "-m", "Add a file named with a tab"]);
    sh(&ws, &["update-ref", "refs/heads/tabbed", &made]);
    sh(&ws, &["reset", "-q"]);

    let pair = json!({ "base": "main", "head": "tabbed" });
    let refused = show(&mut p, json!({ "base": "main", "head": "tabbed", "path": "docs/a\tb.txt" }), None).unwrap_err();
    assert!(refused.contains("holds a control character") && refused.ends_with("Call again without path"), "{refused}");
    // Without path the card is shown: the person picks the file in the screen's list.
    let (answer, card) = show(&mut p, pair, None).unwrap();
    assert_eq!((&answer["files"], &answer["card"], &card["data"]["route"]["path"]), (&json!(1), &json!(true), &json!([])), "{answer}");
}
