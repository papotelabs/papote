//! The handler `decorations`, Git's colours and letters on Files' Explorer rows, as the core's
//! `slot.call` sends it: `{ workspace, slot, args: {} }`, on real temporary repositories.

use serde_json::{Value, json};

use super::{TempDir, handler, plugin, repo, sh, write};
use crate::decorations::{change_item, conflict_item, items};
use crate::status::{Change, Conflict, Status};

fn decorations(lab: &TempDir) -> Vec<Value> {
    let params = json!({ "workspace": "lab", "slot": "files.tree.decorations", "args": {} });
    handler(&mut plugin(lab), "decorations", params).unwrap()["items"].as_array().unwrap().clone()
}

fn find<'a>(list: &'a [Value], path: &str) -> &'a Value {
    list.iter().find(|i| i["path"] == path).unwrap_or_else(|| panic!("no item for {path} in {list:?}"))
}

fn change(path: &str, staged: char, unstaged: char, from: Option<&str>) -> Change {
    Change { path: path.to_owned(), from: from.map(str::to_owned), staged, unstaged, submodule: false }
}

#[test]
fn each_status_letter_has_its_letter_tone_and_title() {
    let cases = [
        (change("u.txt", '?', '?', None), "U", "success", "Untracked"),
        (change("a.txt", 'A', '.', None), "A", "success", "Added"),
        (change("a.txt", '.', 'A', None), "A", "success", "Added"),
        (change("a.txt", 'A', 'M', None), "A", "success", "Added"),
        (change("d.txt", '.', 'D', None), "D", "danger", "Deleted"),
        (change("d.txt", 'D', '.', None), "D", "danger", "Deleted"),
        (change("n.txt", 'R', '.', Some("o.txt")), "R", "primary", "Renamed from o.txt"),
        (change("n.txt", 'R', 'M', Some("o.txt")), "R", "primary", "Renamed from o.txt"),
        (change("c.txt", 'C', '.', Some("o.txt")), "A", "success", "Added, copied from o.txt"),
        (change("m.txt", 'M', '.', None), "M", "warning", "Modified (staged)"),
        (change("m.txt", '.', 'M', None), "M", "warning", "Modified (not staged)"),
        (change("m.txt", 'M', 'M', None), "M", "warning", "Modified (staged and not staged)"),
        (change("t.txt", '.', 'T', None), "M", "warning", "Modified (not staged)"),
    ];
    for (c, letter, tone, title) in cases {
        let got = change_item(&c);
        assert_eq!(got, json!({ "path": c.path, "letter": letter, "tone": tone, "title": title }), "{c:?}");
    }
    let conflict = Conflict { path: "x.txt".into(), code: "UU".into() };
    assert_eq!(conflict_item(&conflict), json!({ "path": "x.txt", "letter": "!", "tone": "danger", "title": "Conflict" }));
}

#[test]
fn conflicts_come_first_and_the_list_is_cut_at_the_most_files() {
    let status = Status {
        changes: vec![change("a", 'M', '.', None), change("b", 'M', '.', None)],
        conflicts: vec![Conflict { path: "c".into(), code: "AA".into() }],
        ..Status::default()
    };
    let paths = |max| items(&status, max).iter().map(|i| i["path"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(paths(10), ["c", "a", "b"]);
    assert_eq!(paths(2), ["c", "a"]);
}

#[test]
fn a_working_folder_is_decorated_file_by_file() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    write(&ws, "gone.txt", "bye\n");
    write(&ws, "old.txt", "a rename keeps its content, long enough to be found again\n");
    sh(&ws, &["add", "."]);
    sh(&ws, &["commit", "-q", "-m", "Second"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\n");
    sh(&ws, &["add", "a.txt"]);
    write(&ws, "b.txt", "bee two\n");
    std::fs::remove_file(ws.join("gone.txt")).unwrap();
    sh(&ws, &["mv", "old.txt", "new.txt"]);
    write(&ws, "src/new.rs", "fn main() {}\n");
    write(&ws, ".gitignore", "ignored.log\n");
    write(&ws, "ignored.log", "noise\n");
    let list = decorations(&lab);
    assert_eq!(find(&list, "a.txt"), &json!({ "path": "a.txt", "letter": "M", "tone": "warning", "title": "Modified (staged)" }));
    assert_eq!(find(&list, "b.txt")["title"], "Modified (not staged)");
    assert_eq!(find(&list, "gone.txt")["letter"], "D");
    assert_eq!(find(&list, "new.txt")["title"], "Renamed from old.txt");
    assert_eq!(find(&list, "src/new.rs")["letter"], "U", "untracked files are listed one by one, not by folder");
    assert!(list.iter().all(|i| i["path"] != "ignored.log"), "ignored files get no item: {list:?}");
}

#[test]
fn a_conflict_is_marked_with_a_bang() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "other"]);
    write(&ws, "a.txt", "one\nother\nthree\n");
    sh(&ws, &["commit", "-q", "-am", "Other"]);
    sh(&ws, &["checkout", "-q", "-"]);
    write(&ws, "a.txt", "one\nmine\nthree\n");
    sh(&ws, &["commit", "-q", "-am", "Mine"]);
    let home = lab.path().join("home");
    let merge = std::process::Command::new("git")
        .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "merge", "other"])
        .current_dir(&ws)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
    let list = decorations(&lab);
    assert_eq!(find(&list, "a.txt"), &json!({ "path": "a.txt", "letter": "!", "tone": "danger", "title": "Conflict" }));
}

#[test]
fn a_branch_with_no_commits_still_marks_untracked_and_added_files() {
    let lab = TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q"]);
    write(&ws, "new.txt", "x\n");
    write(&ws, "added.txt", "y\n");
    sh(&ws, &["add", "added.txt"]);
    let list = decorations(&lab);
    assert_eq!(find(&list, "new.txt")["letter"], "U");
    assert_eq!(find(&list, "added.txt")["letter"], "A");
}

#[test]
fn no_repository_and_no_change_answer_no_item() {
    let lab = TempDir::new();
    write(&lab.ws(), "a.txt", "no repository\n");
    assert_eq!(decorations(&lab), Vec::<Value>::new());
    assert_eq!(decorations(&repo()), Vec::<Value>::new());
}
