//! The handler `line.changes`, Git's change bars in Files' editor, as the core's `slot.call` sends
//! it, on real temporary repositories; and the hunks turned into items.

use serde_json::{Value, json};

use super::{Rig, TempDir, handler, plugin, repo, sh, write};
use crate::linechanges::{MAX_ITEMS, added_items, diff_items};

fn kinds(items: &[Value]) -> Vec<(String, u64, u64, Option<u64>)> {
    items.iter().map(|i| (i["kind"].as_str().unwrap().to_owned(), i["from"].as_u64().unwrap(), i["to"].as_u64().unwrap(), i["count"].as_u64())).collect()
}

fn k(kind: &str, from: u64, to: u64, count: Option<u64>) -> (String, u64, u64, Option<u64>) {
    (kind.to_owned(), from, to, count)
}

#[test]
fn a_pure_insertion_is_added_a_pure_deletion_is_removed_after_its_line() {
    let items = diff_items("a\nb\nc\n", "a\nb\nx\ny\nc\n");
    assert_eq!(kinds(&items), [k("added", 3, 4, None)]);
    assert_eq!(items[0]["title"], "2 lines added");
    let items = diff_items("a\nb\nc\nd\n", "a\nd\n");
    assert_eq!(kinds(&items), [k("removed", 1, 1, Some(2))]);
    assert_eq!(items[0]["title"], "2 lines removed");
    assert_eq!(kinds(&diff_items("a\nb\n", "b\n")), [k("removed", 0, 0, Some(1))], "before line 1");
    assert_eq!(kinds(&diff_items("a\nb\n", "a\n")), [k("removed", 1, 1, Some(1))], "at the end");
}

#[test]
fn a_replacement_is_modified_over_the_new_lines_whatever_the_old_length() {
    assert_eq!(kinds(&diff_items("a\nb\nc\n", "a\nB\nc\n")), [k("modified", 2, 2, None)]);
    assert_eq!(kinds(&diff_items("a\nb\nc\nd\n", "a\nX\nd\n")), [k("modified", 2, 2, None)], "two lines became one");
    assert_eq!(kinds(&diff_items("a\nb\nd\n", "a\nX\nY\nZ\nd\n")), [k("modified", 2, 4, None)], "one became three");
    assert_eq!(diff_items("a\nb\nc\nd\n", "a\nX\nd\n")[0]["title"], "Modified: 2 lines became 1");
}

#[test]
fn separate_edits_are_separate_items_and_equal_texts_none() {
    let old = "1\n2\n3\n4\n5\n6\n7\n";
    assert_eq!(kinds(&diff_items(old, "1\nTWO\n3\n4\n5\n6\n7\n8\n")), [k("modified", 2, 2, None), k("added", 8, 8, None)]);
    assert!(diff_items(old, old).is_empty());
    assert!(diff_items("", "").is_empty());
    assert_eq!(kinds(&diff_items("", "a\nb\n")), [k("added", 1, 2, None)]);
    assert_eq!(kinds(&diff_items("a\nb\n", "")), [k("removed", 0, 0, Some(2))]);
}

#[test]
fn line_endings_are_compared_as_one_and_a_last_line_without_one_is_a_change() {
    assert!(diff_items("a\nb\n", "a\r\nb\r\n").is_empty());
    assert_eq!(kinds(&diff_items("a\r\nb\r\n", "a\nB\n")), [k("modified", 2, 2, None)]);
    assert_eq!(kinds(&diff_items("a\nb", "a\nb\n")), [k("modified", 2, 2, None)]);
}

#[test]
fn a_huge_rewrite_is_one_item_and_the_diff_stays_under_the_cap() {
    let old: String = (0..2 * MAX_ITEMS).map(|n| format!("keep {n}\n")).collect();
    // Every 25th line changed: many hunks, few enough edits to be found.
    let some: String = (0..2 * MAX_ITEMS).map(|n| if n % 25 == 0 { format!("new {n}\n") } else { format!("keep {n}\n") }).collect();
    assert_eq!(diff_items(&old, &some).len(), 2 * MAX_ITEMS / 25);
    let all: String = (0..5000).map(|n| format!("new {n}\n")).collect();
    let items = diff_items(&old, &all);
    assert_eq!(kinds(&items), [k("modified", 1, 5000, None)]);
    assert_eq!(items[0]["title"], "Too many changes to mark line by line");
    assert_eq!(kinds(&added_items("a\nb\nc")), [k("added", 1, 3, None)]);
    assert!(added_items("").is_empty());
}

/// Calls `line.changes` for `path`, live with `text` when given; its answer.
fn ask(p: &mut Rig, path: &str, text: Option<&str>, rev: Option<u64>) -> Value {
    let mut args = json!({ "path": path, "language": "plaintext" });
    match text {
        Some(t) => {
            args["text"] = json!(t);
            args["base"] = json!("v1");
        }
        None => args["version"] = json!("v1"),
    }
    if let Some(rev) = rev {
        args["rev"] = json!(rev);
    }
    handler(p, "line.changes", json!({ "workspace": "lab", "slot": "files.editor.changes", "args": args })).unwrap()
}

fn items_of(answer: &Value) -> Vec<(String, u64, u64, Option<u64>)> {
    kinds(answer["items"].as_array().unwrap())
}

#[test]
fn the_saved_file_is_compared_with_head_and_rev_is_echoed() {
    let lab = repo();
    write(&lab.ws(), "a.txt", "one\nTWO\nthree\nfour\n");
    let mut p = plugin(&lab);
    let answer = ask(&mut p, "a.txt", None, Some(7));
    assert_eq!(items_of(&answer), [k("modified", 2, 2, None), k("added", 4, 4, None)]);
    assert_eq!(answer["rev"], 7);
    assert!(ask(&mut p, "a.txt", None, None).get("rev").is_none(), "no rev asked, none answered");
}

#[test]
fn the_live_text_wins_over_the_file_on_disk_and_nothing_runs_twice_for_head() {
    let lab = repo();
    let mut p = plugin(&lab);
    assert_eq!(items_of(&ask(&mut p, "a.txt", Some("one\ntwo\nthree\n"), Some(1))), []);
    assert_eq!(items_of(&ask(&mut p, "a.txt", Some("one\nthree\n"), Some(2))), [k("removed", 1, 1, Some(1))]);
    assert_eq!(items_of(&ask(&mut p, "a.txt", Some("one\r\ntwo\r\nthree\r\nx\r\n"), Some(3))), [k("added", 4, 4, None)]);
    // The cached HEAD text is dropped when HEAD moves.
    write(&lab.ws(), "a.txt", "one\nthree\n");
    sh(&lab.ws(), &["commit", "-q", "-am", "Drop two"]);
    assert_eq!(items_of(&ask(&mut p, "a.txt", Some("one\nthree\n"), Some(4))), []);
}

#[test]
fn a_file_not_in_head_is_added_whole_unless_it_is_ignored() {
    let lab = repo();
    write(&lab.ws(), "new.txt", "x\ny\n");
    write(&lab.ws(), ".gitignore", "*.log\n");
    write(&lab.ws(), "debug.log", "noise\n");
    let mut p = plugin(&lab);
    assert_eq!(items_of(&ask(&mut p, "new.txt", None, Some(1))), [k("added", 1, 2, None)]);
    assert_eq!(items_of(&ask(&mut p, "new.txt", Some("x\ny\nz\n"), Some(2))), [k("added", 1, 3, None)]);
    assert_eq!(items_of(&ask(&mut p, "new.txt", Some(""), Some(3))), []);
    assert_eq!(items_of(&ask(&mut p, "debug.log", None, Some(4))), [], "an ignored file has no bar");
    assert_eq!(items_of(&ask(&mut p, "missing.txt", None, Some(5))), [], "not on disk");
}

#[test]
fn a_file_saved_or_taken_out_of_gitignore_gets_its_bars_while_head_stays() {
    let lab = repo();
    write(&lab.ws(), ".gitignore", "*.log\n");
    write(&lab.ws(), "debug.log", "noise\n");
    let mut p = plugin(&lab);
    assert_eq!(items_of(&ask(&mut p, "debug.log", None, Some(1))), [], "ignored");
    assert_eq!(items_of(&ask(&mut p, "later.txt", None, Some(2))), [], "not on disk yet");
    write(&lab.ws(), ".gitignore", "");
    write(&lab.ws(), "later.txt", "a\n");
    assert_eq!(items_of(&ask(&mut p, "debug.log", None, Some(3))), [k("added", 1, 1, None)]);
    assert_eq!(items_of(&ask(&mut p, "later.txt", None, Some(4))), [k("added", 1, 1, None)]);
}

#[test]
fn no_bars_without_a_head_binary_or_above_the_size_limit() {
    let lab = TempDir::new();
    sh(&lab.ws(), &["init", "-q"]);
    write(&lab.ws(), "a.txt", "unborn\n");
    assert_eq!(ask(&mut plugin(&lab), "a.txt", None, Some(9)), json!({ "items": [], "rev": 9 }));

    let lab = TempDir::new();
    write(&lab.ws(), "a.txt", "no repository\n");
    assert_eq!(ask(&mut plugin(&lab), "a.txt", None, Some(9)), json!({ "items": [], "rev": 9 }), "the rev still comes back");

    let lab = repo();
    write(&lab.ws(), "big.txt", &"x\n".repeat(2000));
    sh(&lab.ws(), &["add", "big.txt"]);
    sh(&lab.ws(), &["commit", "-q", "-m", "Big"]);
    write(&lab.ws(), "big.txt", &format!("{}y\n", "x\n".repeat(2000)));
    let mut p = plugin(&lab);
    assert_eq!(items_of(&ask(&mut p, "big.txt", None, Some(1))), [k("added", 2001, 2001, None)]);
    p.plugin.limits.apply(&json!({ "maxBlameKB": 2 }));
    assert_eq!(items_of(&ask(&mut p, "big.txt", None, Some(2))), [], "above maxBlameKB");

    let lab = repo();
    write(&lab.ws(), "bin.dat", "a\0b\n");
    sh(&lab.ws(), &["add", "bin.dat"]);
    sh(&lab.ws(), &["commit", "-q", "-m", "Binary"]);
    write(&lab.ws(), "bin.dat", "a\0c\n");
    assert_eq!(items_of(&ask(&mut plugin(&lab), "bin.dat", None, Some(1))), []);
}

#[test]
fn a_path_out_of_the_repository_is_refused() {
    let lab = repo();
    let params = json!({ "workspace": "lab", "slot": "files.editor.changes", "args": { "path": "../out.txt", "rev": 1 } });
    assert!(handler(&mut plugin(&lab), "line.changes", params).unwrap_err().contains(".."));
}
