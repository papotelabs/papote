//! The handlers of the History, Blame and Conflict views (`explore.rs`) through the protocol, on
//! real temporary repositories.

use serde_json::{Value, json};

use super::{TempDir, git_command, handler, plugin, repo, sh, write};

/// `a.txt` changed on `main` and on `side` (line 2), then `side` merged into `main`: a conflict.
fn conflicted() -> TempDir {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "side"]);
    write(&ws, "a.txt", "one\nfrom side\nthree\n");
    sh(&ws, &["commit", "-q", "-am", "Side"]);
    sh(&ws, &["checkout", "-q", "main"]);
    write(&ws, "a.txt", "one\nfrom main\nthree\n");
    sh(&ws, &["commit", "-q", "-am", "Main"]);
    let home = lab.path().join("home");
    let merge = git_command()
        .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "merge", "side"])
        .current_dir(&ws)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
    lab
}

fn subjects(page: &Value) -> Vec<&str> {
    page["commits"].as_array().unwrap().iter().map(|c| c["subject"].as_str().unwrap()).collect()
}

#[test]
fn history_pages_the_log_with_parents_and_refs() {
    let lab = repo();
    let ws = lab.ws();
    for n in 2..=4 {
        write(&ws, "a.txt", &format!("one\ntwo\nthree\n{n}\n"));
        sh(&ws, &["commit", "-q", "-am", &format!("Commit {n}")]);
    }
    sh(&ws, &["tag", "v1", "HEAD~1"]);
    let mut p = plugin(&lab);
    let first = handler(&mut p, "history", json!({ "limit": 3 })).unwrap();
    assert_eq!(subjects(&first), ["Commit 4", "Commit 3", "Commit 2"]);
    assert_eq!(first["more"], true);
    let head = &first["commits"][0];
    assert_eq!(head["parents"], json!([first["commits"][1]["hash"]]));
    assert_eq!(head["refs"], json!([{ "name": "HEAD", "kind": "head" }, { "name": "main", "kind": "branch" }]));
    assert_eq!(first["commits"][1]["refs"], json!([{ "name": "v1", "kind": "tag" }]));
    assert_eq!(head["author"], "Ada");
    assert_eq!(head["date"], "2026-11-20T10:00:00+01:00");
    let second = handler(&mut p, "history", json!({ "skip": 3, "limit": 3 })).unwrap();
    assert_eq!(subjects(&second), ["First"]);
    assert_eq!(second["more"], false);
    assert_eq!(second["commits"][0]["parents"], json!([]));
}

#[test]
fn history_is_capped_by_commits_listed_and_follows_a_file() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "b\n");
    sh(&ws, &["add", "b.txt"]);
    sh(&ws, &["commit", "-q", "-m", "Add b"]);
    write(&ws, "a.txt", "changed\n");
    sh(&ws, &["commit", "-q", "-am", "Change a"]);
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "commitsListed": 2 }));
    let page = handler(&mut p, "history", json!({ "limit": 50 })).unwrap();
    assert_eq!((subjects(&page).len(), page["more"].clone()), (2, json!(true)));
    let of_a = handler(&mut p, "history", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(subjects(&of_a), ["Change a", "First"]);
}

#[test]
fn history_of_a_branch_with_no_commits_is_empty_and_bad_arguments_are_refused() {
    let lab = super::TempDir::new();
    sh(&lab.ws(), &["init", "-q"]);
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "history", json!({})).unwrap()["commits"], json!([]));
    let lab = repo();
    let mut p = plugin(&lab);
    assert!(handler(&mut p, "history", json!({ "rev": "--all" })).is_err());
    assert!(handler(&mut p, "history", json!({ "path": "../x" })).is_err());
    assert!(handler(&mut p, "history", json!({ "skip": -1 })).is_err());
    assert!(handler(&mut p, "history", json!({ "other": 1 })).is_err());
}

#[test]
fn blame_gives_the_text_and_its_runs_with_uncommitted_lines() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\n");
    let answer = handler(&mut plugin(&lab), "blame", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(answer["state"], "ok");
    assert_eq!(answer["text"], "one\ntwo\nthree\nfour\n");
    let rows = answer["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0]["start"].clone(), rows[0]["end"].clone(), rows[0]["author"].clone()), (json!(1), json!(3), json!("Ada")));
    assert_eq!(rows[0]["hash"].as_str().unwrap().len(), 40);
    assert_eq!(rows[0]["summary"], "First");
    assert_eq!(rows[1]["uncommitted"], true);
    assert_eq!((rows[1]["start"].clone(), rows[1]["end"].clone()), (json!(4), json!(4)));
}

#[test]
fn blame_says_why_it_has_nothing_to_draw() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "new.txt", "x\n");
    std::fs::write(ws.join("bin.dat"), b"a\0b").unwrap();
    sh(&ws, &["add", "bin.dat"]);
    sh(&ws, &["commit", "-q", "-m", "Binary"]);
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "blame", json!({ "path": "new.txt" })).unwrap()["state"], "untracked");
    assert_eq!(handler(&mut p, "blame", json!({ "path": "nothing.txt" })).unwrap()["state"], "missing");
    assert_eq!(handler(&mut p, "blame", json!({ "path": "bin.dat" })).unwrap()["state"], "binary");
    p.plugin.limits.apply(&json!({ "maxBlameKB": 1 }));
    write(&ws, "a.txt", &"line\n".repeat(400));
    assert_eq!(handler(&mut p, "blame", json!({ "path": "a.txt" })).unwrap()["state"], "too-large");
    let empty = super::TempDir::new();
    sh(&empty.ws(), &["init", "-q"]);
    assert_eq!(handler(&mut plugin(&empty), "blame", json!({ "path": "a.txt" })).unwrap()["state"], "no-commits");
}

#[test]
fn conflict_reads_the_marked_text_and_resolve_writes_the_choice_without_staging() {
    let lab = conflicted();
    let mut p = plugin(&lab);
    let read = handler(&mut p, "conflict", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(read["state"], "ok");
    let text = read["text"].as_str().unwrap();
    assert!(text.contains("<<<<<<< ") && text.contains("from side") && text.contains("from main") && text.contains(">>>>>>> side"), "{text}");
    let done = handler(&mut p, "resolve", json!({ "path": "a.txt", "text": "one\nboth\nthree\n" })).unwrap();
    assert_eq!((done["ok"].clone(), done["markers"].clone()), (json!(true), json!(0)));
    assert_eq!(std::fs::read_to_string(lab.ws().join("a.txt")).unwrap(), "one\nboth\nthree\n");
    // Still in conflict for git until it is staged.
    assert!(sh(&lab.ws(), &["ls-files", "-u"]).contains("a.txt"));
    let again = handler(&mut p, "resolve", json!({ "path": "a.txt", "text": "<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\n" })).unwrap();
    assert_eq!((again["ok"].clone(), again["markers"].clone()), (json!(true), json!(1)));
    // Markers left: staging, which marks it resolved, is refused.
    assert_eq!(handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap()["reason"], "markers");
    assert!(sh(&lab.ws(), &["ls-files", "-u"]).contains("a.txt"));
    handler(&mut p, "resolve", json!({ "path": "a.txt", "text": "one\nboth\nthree\n" })).unwrap();
    assert_eq!(handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap()["ok"], true);
    assert_eq!(sh(&lab.ws(), &["ls-files", "-u"]), "");
}

#[test]
fn conflict_and_resolve_refuse_a_file_that_is_not_in_conflict() {
    let lab = conflicted();
    let ws = lab.ws();
    write(&ws, "other.txt", "keep\n");
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "conflict", json!({ "path": "other.txt" })).unwrap()["state"], "not-conflicted");
    let refused = handler(&mut p, "resolve", json!({ "path": "other.txt", "text": "overwritten" })).unwrap();
    assert_eq!((refused["ok"].clone(), refused["reason"].clone()), (json!(false), json!("not-conflicted")));
    assert_eq!(std::fs::read_to_string(ws.join("other.txt")).unwrap(), "keep\n");
    assert!(handler(&mut p, "resolve", json!({ "path": "../a.txt", "text": "x" })).is_err());
    assert!(handler(&mut p, "resolve", json!({ "path": "a.txt" })).is_err());
    let big = "x".repeat(2 * 1024 * 1024 + 1);
    assert_eq!(handler(&mut p, "resolve", json!({ "path": "a.txt", "text": big })).unwrap()["reason"], "too-large");
}

/// `a.txt` deleted on `main` and changed on `side`, or the other way round with `main_deletes`
/// false, then `side` merged into `main`: a modify/delete conflict.
fn deleted_on_one_side(main_deletes: bool) -> TempDir {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "side"]);
    if main_deletes {
        write(&ws, "a.txt", "one\nfrom side\nthree\n");
        sh(&ws, &["commit", "-q", "-am", "Side"]);
    } else {
        sh(&ws, &["rm", "-q", "a.txt"]);
        sh(&ws, &["commit", "-q", "-m", "Side deletes"]);
    }
    sh(&ws, &["checkout", "-q", "main"]);
    if main_deletes {
        sh(&ws, &["rm", "-q", "a.txt"]);
        sh(&ws, &["commit", "-q", "-m", "Main deletes"]);
    } else {
        write(&ws, "a.txt", "one\nfrom main\nthree\n");
        sh(&ws, &["commit", "-q", "-am", "Main"]);
    }
    let home = lab.path().join("home");
    let merge = git_command()
        .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "merge", "side"])
        .current_dir(&ws)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
    lab
}

#[test]
fn a_file_deleted_on_one_side_says_which_and_is_kept_or_deleted() {
    // Deleted in HEAD: the working folder holds the side's text, with no marker.
    let lab = deleted_on_one_side(true);
    let mut p = plugin(&lab);
    let read = handler(&mut p, "conflict", json!({ "path": "a.txt" })).unwrap();
    assert_eq!((read["state"].clone(), read["deletedBy"].clone(), read["exists"].clone()), (json!("deleted"), json!("ours"), json!(true)));
    assert_eq!(read["how"], "deleted-by-us");
    assert!(read["message"].as_str().unwrap().contains("deleted in HEAD"), "{read}");
    // Kept: staging it takes the side's text.
    assert_eq!(handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap()["ok"], true);
    assert_eq!(sh(&lab.ws(), &["ls-files", "-u"]), "");
    assert!(sh(&lab.ws(), &["ls-files"]).contains("a.txt"));

    // Deleted on the side merged in, and deleted here too.
    let lab = deleted_on_one_side(false);
    let mut p = plugin(&lab);
    let read = handler(&mut p, "conflict", json!({ "path": "a.txt" })).unwrap();
    assert_eq!((read["state"].clone(), read["deletedBy"].clone()), (json!("deleted"), json!("theirs")));
    let done = handler(&mut p, "resolve", json!({ "path": "a.txt", "delete": true })).unwrap();
    assert_eq!((done["ok"].clone(), done["deleted"].clone()), (json!(true), json!(true)));
    assert!(!lab.ws().join("a.txt").exists());
    assert_eq!(sh(&lab.ws(), &["ls-files", "-u"]), "");
    assert!(!sh(&lab.ws(), &["ls-files"]).contains("a.txt"));
    // Resolved: deleting again is refused.
    assert_eq!(handler(&mut p, "resolve", json!({ "path": "a.txt", "delete": true })).unwrap()["reason"], "not-conflicted");
}

#[test]
fn a_file_each_side_renamed_elsewhere_is_said_deleted_on_both_and_added_on_one() {
    // a.txt renamed to b.txt here and to c.txt on the side merged in: git leaves a.txt with its
    // base alone, b.txt with ours alone and c.txt with theirs alone.
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "side"]);
    sh(&ws, &["mv", "a.txt", "c.txt"]);
    sh(&ws, &["commit", "-q", "-m", "Side renames"]);
    sh(&ws, &["checkout", "-q", "main"]);
    sh(&ws, &["mv", "a.txt", "b.txt"]);
    sh(&ws, &["commit", "-q", "-m", "Main renames"]);
    let home = lab.path().join("home");
    let merge = git_command()
        .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "merge", "side"])
        .current_dir(&ws)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
    let mut p = plugin(&lab);
    let read = |p: &mut super::Rig, path: &str| handler(p, "conflict", json!({ "path": path })).unwrap();
    let a = read(&mut p, "a.txt");
    assert_eq!((a["state"].as_str(), a["how"].as_str()), (Some("deleted"), Some("deleted-by-both")), "{a}");
    assert!(a["message"].as_str().unwrap().contains("deleted on both sides"), "{a}");
    let b = read(&mut p, "b.txt");
    assert_eq!((b["how"].as_str(), b["deletedBy"].as_str()), (Some("added-by-us"), Some("theirs")), "{b}");
    assert!(b["message"].as_str().unwrap().starts_with("b.txt is only in HEAD"), "{b}");
    let c = read(&mut p, "c.txt");
    assert_eq!((c["how"].as_str(), c["deletedBy"].as_str()), (Some("added-by-them"), Some("ours")), "{c}");
    assert!(c["message"].as_str().unwrap().starts_with("c.txt is only in the side merged in"), "{c}");
    // Deleting resolves the one deleted on both sides.
    assert_eq!(handler(&mut p, "resolve", json!({ "path": "a.txt", "delete": true })).unwrap()["ok"], true);
}

#[test]
fn deleting_is_refused_for_a_conflict_both_sides_have() {
    let lab = conflicted();
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "resolve", json!({ "path": "a.txt", "delete": true })).unwrap()["reason"], "not-deleted");
    assert!(lab.ws().join("a.txt").exists());
    assert!(handler(&mut p, "resolve", json!({ "path": "a.txt", "delete": "yes" })).is_err());
}

#[test]
fn markers_left_counts_the_conflicts_a_text_still_has() {
    use crate::explore::markers_left;
    assert_eq!(markers_left("a\n<<<<<<< x\nb\n=======\nc\n>>>>>>> y\n<<<<<<<\n"), 2);
    assert_eq!(markers_left("a <<<<<<< not a marker\n"), 0);
}

#[test]
fn a_blame_whose_rows_would_pass_an_answer_line_says_so_instead() {
    let lab = repo();
    let ws = lab.ws();
    let lines = 40_000;
    write(&ws, "many.txt", &(0..lines).map(|n| format!("l{n}\n")).collect::<String>());
    sh(&ws, &["add", "many.txt"]);
    sh(&ws, &["commit", "-q", "-m", "Many"]);
    // Every other line from another commit: a row per line.
    write(&ws, "many.txt", &(0..lines).map(|n| if n % 2 == 0 { format!("L{n}\n") } else { format!("l{n}\n") }).collect::<String>());
    sh(&ws, &["commit", "-q", "-am", "Every other line"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "blame", json!({ "path": "many.txt" })).unwrap();
    assert_eq!(answer["state"], "too-large", "{}", answer.to_string().chars().take(300).collect::<String>());
    assert!(answer["message"].as_str().unwrap().contains("range"));
    let error = super::call(&mut p, "blame", json!({ "path": "many.txt" })).unwrap_err();
    assert!(error.contains("range of lines"), "{error}");
    // A range keeps it small.
    let some = super::call(&mut p, "blame", json!({ "path": "many.txt", "start": 1, "end": 100 })).unwrap();
    assert_eq!(some["rows"].as_array().unwrap().len(), 100);
}
