//! Folded rows of a review (`review_fold.rs`): `review.open` marks what the settings fold, each
//! reason alone, and `review.foldTest` answers for a path. Through the protocol, on real repositories.

use serde_json::{Value, json};

use super::{Rig, TempDir, handler, plugin, repo, sh, write};

fn ten(prefix: &str) -> String {
    (0..10).map(|i| format!("{prefix} line number {i}\n")).collect()
}

/// `main` has a.txt, old.txt and old2.txt (ten lines each) and gone.txt (over 1 KB); `feature` has
/// Cargo.lock, a minified file and a dist file added, old.txt moved as is, old2.txt moved and
/// edited, big.txt added (over 1 KB), gone.txt removed, small.txt added and a.txt edited.
fn lab() -> TempDir {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "old.txt", &ten("old"));
    write(&ws, "old2.txt", &ten("older"));
    write(&ws, "gone.txt", &"a line of text\n".repeat(200));
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Base"]);
    sh(&ws, &["checkout", "-q", "-b", "feature"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\n");
    write(&ws, "Cargo.lock", "# lock\n");
    write(&ws, "web/app.min.js", "var a=1;\n");
    write(&ws, "web/dist/out.js", "out\n");
    write(&ws, "big.txt", &"line of text\n".repeat(200));
    write(&ws, "small.txt", "x\n");
    sh(&ws, &["mv", "old.txt", "moved.txt"]);
    sh(&ws, &["mv", "old2.txt", "moved2.txt"]);
    write(&ws, "moved2.txt", &ten("older").replace("line number 3", "line number three"));
    sh(&ws, &["rm", "-q", "gone.txt"]);
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Feature"]);
    lab
}

fn rig(lab: &TempDir, settings: Value) -> Rig {
    let mut p = plugin(lab);
    p.plugin.limits.apply(&json!({ "maxDiffKB": 1 }));
    p.plugin.limits.apply(&settings);
    p
}

fn source() -> Value {
    json!({ "kind": "branches", "base": "main", "head": "feature" })
}

fn open(p: &mut Rig) -> Value {
    let a = handler(p, "review.open", json!({ "source": source() })).unwrap();
    assert_eq!(a["state"], "ok", "{a}");
    a
}

/// Each row's `folded` by path, null when absent.
fn folded(answer: &Value) -> Vec<(String, Value)> {
    answer["files"].as_array().unwrap().iter().map(|f| (f["path"].as_str().unwrap().to_owned(), f.get("folded").cloned().unwrap_or(Value::Null))).collect()
}

fn of(answer: &Value, path: &str) -> Value {
    folded(answer).into_iter().find(|(p, _)| p == path).unwrap_or_else(|| panic!("no row {path}: {answer}")).1
}

#[test]
fn each_reason_folds_its_rows_and_the_others_are_left_alone() {
    let lab = lab();
    let mut p = rig(&lab, json!({}));
    let a = open(&mut p);
    assert_eq!(of(&a, "Cargo.lock"), json!({ "reason": "pattern", "pattern": "**/Cargo.lock" }));
    assert_eq!(of(&a, "web/app.min.js"), json!({ "reason": "pattern", "pattern": "**/*.min.js" }));
    assert_eq!(of(&a, "web/dist/out.js"), json!({ "reason": "pattern", "pattern": "**/dist/**" }));
    assert_eq!(of(&a, "moved.txt"), json!({ "reason": "rename" }));
    assert_eq!(of(&a, "big.txt"), json!({ "reason": "large" }));
    assert_eq!(of(&a, "gone.txt"), json!({ "reason": "large" }), "a side above the limit, though removed");
    for plain in ["a.txt", "small.txt", "moved2.txt"] {
        assert_eq!(of(&a, plain), Value::Null, "{plain}: {a}");
    }
    assert_eq!(a["files"].as_array().unwrap().len(), 9, "folded rows stay in the list and the counts: {a}");
    assert_eq!(a["counts"]["unreviewed"], 9);
}

#[test]
fn a_rename_with_an_edit_is_not_a_rename_without_one() {
    let lab = lab();
    let mut p = rig(&lab, json!({}));
    let a = open(&mut p);
    let row = |path: &str| a["files"].as_array().unwrap().iter().find(|f| f["path"] == path).unwrap().clone();
    assert_eq!((row("moved.txt")["letter"].clone(), row("moved.txt")["from"].clone()), (json!("R"), json!("old.txt")));
    assert_eq!(row("moved2.txt")["letter"], "R");
    assert!(row("moved2.txt").get("folded").is_none());
}

#[test]
fn a_pattern_beats_the_other_reasons() {
    let lab = lab();
    let mut p = rig(&lab, json!({ "reviewFold": ["big.txt", "moved.txt"] }));
    let a = open(&mut p);
    assert_eq!(of(&a, "big.txt"), json!({ "reason": "pattern", "pattern": "big.txt" }));
    assert_eq!(of(&a, "moved.txt"), json!({ "reason": "pattern", "pattern": "moved.txt" }));
    assert_eq!(of(&a, "Cargo.lock"), Value::Null, "the list replaces the defaults");
}

#[test]
fn an_empty_list_folds_no_pattern_and_each_flag_turns_its_rule_off() {
    let lab = lab();
    let mut p = rig(&lab, json!({ "reviewFold": [] }));
    let a = open(&mut p);
    assert_eq!(of(&a, "Cargo.lock"), Value::Null);
    assert_eq!((of(&a, "moved.txt"), of(&a, "big.txt")), (json!({ "reason": "rename" }), json!({ "reason": "large" })));

    p.plugin.limits.apply(&json!({ "reviewFoldRenames": false }));
    let a = open(&mut p);
    assert_eq!((of(&a, "moved.txt"), of(&a, "big.txt")), (Value::Null, json!({ "reason": "large" })));

    p.plugin.limits.apply(&json!({ "reviewFoldLarge": false }));
    let a = open(&mut p);
    assert!(folded(&a).iter().all(|(_, f)| f.is_null()), "{a}");

    p.plugin.limits.apply(&json!({ "reviewFold": ["**/Cargo.lock"] }));
    assert_eq!(of(&open(&mut p), "Cargo.lock"), json!({ "reason": "pattern", "pattern": "**/Cargo.lock" }));
}

#[test]
fn a_bang_pattern_unfolds_a_default() {
    let lab = lab();
    let mut p = rig(&lab, json!({ "reviewFold": ["**/*.min.js", "**/dist/**", "!web/dist/out.js"] }));
    let a = open(&mut p);
    assert_eq!(of(&a, "web/dist/out.js"), Value::Null);
    assert_eq!(of(&a, "web/app.min.js")["pattern"], "**/*.min.js");
}

#[test]
fn the_size_limit_is_the_one_of_the_diff() {
    let lab = lab();
    let mut p = rig(&lab, json!({ "maxDiffKB": 4 }));
    let a = open(&mut p);
    assert_eq!((of(&a, "big.txt"), of(&a, "gone.txt")), (Value::Null, Value::Null), "2.6 KB and 3 KB are under 4 KB");
}

#[test]
fn a_folded_file_still_gives_its_diff() {
    let lab = lab();
    let mut p = rig(&lab, json!({}));
    let a = open(&mut p);
    assert_eq!(of(&a, "Cargo.lock")["reason"], "pattern");
    let file = handler(&mut p, "review.file", json!({ "source": source(), "path": "Cargo.lock" })).unwrap();
    assert_eq!(file["added"], 1, "{file}");
    assert!(file.get("tooLarge").is_none_or(|t| t == false), "{file}");
    let moved = handler(&mut p, "review.file", json!({ "source": source(), "path": "moved.txt" })).unwrap();
    assert_eq!((moved["path"].clone(), moved["noChange"].clone()), (json!("moved.txt"), json!(false)), "{moved}");
    let big = handler(&mut p, "review.file", json!({ "source": source(), "path": "big.txt" })).unwrap();
    assert_eq!(big["tooLarge"], true, "a large file answers as it always did: {big}");
}

/// Under `core.autocrlf=true` git keeps LF and the working file has CRLF: git diffs them as equal
/// lines, so the sides `ui-diff` compares must be in the same form, or every line shows as changed.
#[test]
fn a_crlf_working_file_is_compared_in_the_form_git_diffs() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["config", "core.autocrlf", "true"]);
    let base = "lockfileVersion: '9.0'\r\n".to_owned() + &"  a: 1\r\n".repeat(50);
    write(&ws, "pnpm-lock.yaml", &base);
    sh(&ws, &["-c", "core.autocrlf=true", "add", "pnpm-lock.yaml"]);
    sh(&ws, &["-c", "core.autocrlf=true", "commit", "-q", "-m", "Lock"]);
    write(&ws, "pnpm-lock.yaml", &format!("{base}  b: 2\r\n  c: 3\r\n"));
    let mut p = rig(&lab, json!({ "maxDiffKB": 512 }));
    let source = json!({ "kind": "folder", "base": "main" });
    let a = handler(&mut p, "review.open", json!({ "source": source })).unwrap();
    assert_eq!(of(&a, "pnpm-lock.yaml")["reason"], "pattern", "{a}");
    let file = handler(&mut p, "review.file", json!({ "source": source, "path": "pnpm-lock.yaml" })).unwrap();
    assert_eq!((file["added"].as_u64(), file["removed"].as_u64(), file["b"]["ref"].as_str()), (Some(2), Some(0), Some("worktree")), "{file}");
    let text = |p: &mut Rig, side: Value| handler(p, "side.open", side).unwrap()["text"].as_str().unwrap().to_owned();
    let worktree = text(&mut p, json!({ "path": "pnpm-lock.yaml", "ref": "worktree" }));
    let merge_base = text(&mut p, json!({ "path": "pnpm-lock.yaml", "ref": "commit", "commit": file["a"]["commit"] }));
    assert_eq!(worktree, format!("{merge_base}  b: 2\r\n  c: 3\r\n"), "the base side differs from the working file only by the two lines git counts");
    let index = text(&mut p, json!({ "path": "pnpm-lock.yaml", "ref": "index" }));
    assert_eq!(index, base, "the Changes tab's index side too");
}

#[test]
fn the_working_folder_folds_untracked_files_too() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "big.txt", &"line of text\n".repeat(200));
    write(&ws, "Cargo.lock", "# lock\n");
    write(&ws, "plain.txt", "x\n");
    let mut p = rig(&lab, json!({}));
    let a = handler(&mut p, "review.open", json!({ "source": { "kind": "folder", "base": "main" } })).unwrap();
    assert_eq!(a["state"], "ok", "{a}");
    assert_eq!(of(&a, "big.txt"), json!({ "reason": "large" }), "{a}");
    assert_eq!(of(&a, "Cargo.lock")["reason"], "pattern");
    assert_eq!(of(&a, "plain.txt"), Value::Null);
}

#[test]
fn an_empty_review_has_nothing_to_fold() {
    let lab = repo();
    let mut p = rig(&lab, json!({}));
    let a = handler(&mut p, "review.open", json!({ "source": { "kind": "folder", "base": "main" } })).unwrap();
    assert_eq!(a["files"], json!([]), "{a}");
}

#[test]
fn fold_test_says_which_pattern_folds_a_path() {
    let lab = repo();
    let mut p = rig(&lab, json!({}));
    let test = |p: &mut Rig, path: &str| handler(p, "review.foldTest", json!({ "path": path })).unwrap();
    assert_eq!(
        test(&mut p, "crates/x/Cargo.lock"),
        json!({ "state": "ok", "path": "crates/x/Cargo.lock", "folded": true, "reason": "pattern", "pattern": "**/Cargo.lock" })
    );
    assert_eq!(test(&mut p, "src/main.rs"), json!({ "state": "ok", "path": "src/main.rs", "folded": false }));
    assert_eq!(test(&mut p, "")["folded"], false);
    assert_eq!(test(&mut p, "a//b")["folded"], false);

    p.plugin.limits.apply(&json!({ "reviewFold": ["# note", "src/**", "!src/keep.rs", "  "] }));
    assert_eq!(test(&mut p, "src/a.rs")["pattern"], "src/**");
    assert_eq!(test(&mut p, "src/keep.rs")["folded"], false);
    assert_eq!(test(&mut p, "Cargo.lock")["folded"], false, "the list replaced the defaults");
    p.plugin.limits.apply(&json!({ "reviewFold": [] }));
    assert_eq!(test(&mut p, "src/a.rs")["folded"], false);
}

#[test]
fn fold_test_refuses_a_bad_call_and_needs_no_commit() {
    let lab = super::TempDir::new();
    sh(&lab.ws(), &["init", "-q"]);
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "review.foldTest", json!({ "path": "Cargo.lock" })).unwrap()["folded"], true, "an unborn repository answers too");
    assert!(handler(&mut p, "review.foldTest", json!({})).is_err());
    assert!(handler(&mut p, "review.foldTest", json!({ "path": 3 })).is_err());
    assert!(handler(&mut p, "review.foldTest", json!({ "path": "a", "x": 1 })).is_err());
}
