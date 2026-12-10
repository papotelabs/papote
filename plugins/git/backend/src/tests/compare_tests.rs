//! The comparison of two refs (`compare.rs`): the ref names taken and refused, the parsers, and
//! `compare`, `compare.file` and the `commit` sides through the protocol on real temporary
//! repositories, as a pull request's diff: from the merge base, never from the base's tip.

use serde_json::{Value, json};

use super::{TempDir, handler, plugin, repo, sh, write};
use crate::compare::{commit_id, parse_name_status, ref_name, remote_matches};

#[test]
fn ref_names_are_what_check_ref_format_takes() {
    for good in ["main", "feature/x", "origin/main", "refs/pull/12/head", "v1.0", "abc1234", "HEAD", "fix-1_2"] {
        assert_eq!(ref_name(good).as_deref(), Ok(good), "{good} refused");
    }
    let long = "a".repeat(257);
    for bad in [
        "",
        "-x",
        "--output=/tmp/x",
        "a..b",
        "a b",
        "a~1",
        "x^",
        "a:b",
        "@{u}",
        "x@{1}",
        "@",
        "a/",
        "/a",
        "a//b",
        "a.",
        ".a",
        "a/.b",
        "x.lock",
        "a*",
        "a?",
        "a[",
        "a\\b",
        "a\tb",
        "a\nb",
        "a\u{7f}",
        long.as_str(),
    ] {
        assert!(ref_name(bad).is_err(), "{bad:?} taken");
    }
    assert!(ref_name("-x").unwrap_err().contains("may not start with -"));
}

#[test]
fn commit_ids_are_full_lowercase_hashes() {
    assert!(commit_id(&"a".repeat(40)).is_ok());
    assert!(commit_id(&"0".repeat(64)).is_ok());
    let (upper, not_hex, dashed) = ("A".repeat(40), "g".repeat(40), format!("-{}", "a".repeat(39)));
    for bad in ["abc1234", upper.as_str(), not_hex.as_str(), "-", dashed.as_str(), "HEAD"] {
        assert!(commit_id(bad).is_err(), "{bad} taken");
    }
}

#[test]
fn parses_name_status_with_renames() {
    let out = b"M\0a.txt\0R087\0old.rs\0new.rs\0A\0dir/b.txt\0D\0gone\0";
    assert_eq!(parse_name_status(out), [("M", "a.txt"), ("R", "new.rs"), ("A", "dir/b.txt"), ("D", "gone")].map(|(l, p)| (l.to_owned(), p.to_owned())));
}

#[test]
fn finds_the_one_remote_branch_of_a_name() {
    let listing = "refs/remotes/origin/HEAD\nrefs/remotes/origin/feature/x\nrefs/remotes/fork/feature/x\nrefs/remotes/origin/x\n";
    assert_eq!(remote_matches(listing, "x"), ["refs/remotes/origin/x"]);
    assert_eq!(remote_matches(listing, "feature/x").len(), 2);
    assert!(remote_matches(listing, "y").is_empty());
}

/// `main` with `a.txt` and `old.txt`; `feature` from it changes `a.txt`, adds `src/new.rs`, renames
/// `old.txt` and deletes nothing; `main` then moves on with `later.txt`, which a PR does not show.
fn pr_repo() -> TempDir {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "old.txt", "keep\nthese\nlines\nas\nthey\nare\n");
    sh(&ws, &["add", "."]);
    sh(&ws, &["commit", "-q", "-m", "Second"]);
    sh(&ws, &["checkout", "-q", "-b", "feature"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\n");
    write(&ws, "src/new.rs", "fn main() {}\n");
    sh(&ws, &["mv", "old.txt", "renamed.txt"]);
    sh(&ws, &["add", "."]);
    sh(&ws, &["commit", "-q", "-m", "Feature"]);
    sh(&ws, &["checkout", "-q", "main"]);
    write(&ws, "later.txt", "after the branch\n");
    sh(&ws, &["add", "."]);
    sh(&ws, &["commit", "-q", "-m", "Later on main"]);
    lab
}

fn rows(answer: &Value) -> Vec<String> {
    answer["files"].as_array().unwrap().iter().map(|r| format!("{} {}", r["letter"].as_str().unwrap(), r["path"].as_str().unwrap())).collect()
}

#[test]
fn compare_lists_the_files_from_the_merge_base_with_counts() {
    let lab = pr_repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "compare", json!({ "base": "main", "head": "feature" })).unwrap();
    assert_eq!(answer["state"], "ok", "{answer}");
    assert_eq!(rows(&answer), ["M a.txt", "R renamed.txt", "A src/new.rs"]);
    assert_eq!(answer["files"][0]["added"], 1);
    assert_eq!(answer["files"][1]["from"], "old.txt");
    assert_eq!((answer["total"].as_u64(), answer["listed"].as_u64(), answer["truncated"].as_bool()), (Some(3), Some(3), Some(false)));
    assert_eq!(answer["added"], 2);
    let merge_base = sh(&ws, &["merge-base", "main", "feature"]);
    assert_eq!(answer["mergeBase"], merge_base.as_str());
    assert_eq!(answer["head"]["commit"], sh(&ws, &["rev-parse", "feature"]).as_str());
    assert_eq!(answer["base"]["ref"], "main");
    assert_eq!(answer["head"]["short"].as_str().map(str::len), Some(7));

    p.plugin.limits.apply(&json!({ "maxStatusFiles": 2 }));
    let capped = handler(&mut p, "compare", json!({ "base": "main", "head": "feature" })).unwrap();
    assert_eq!((capped["total"].as_u64(), capped["listed"].as_u64(), capped["truncated"].as_bool()), (Some(3), Some(2), Some(true)));
}

#[test]
fn compare_says_a_missing_ref_and_refuses_an_option() {
    let lab = pr_repo();
    let mut p = plugin(&lab);
    let missing = handler(&mut p, "compare", json!({ "base": "main", "head": "pr/42" })).unwrap();
    assert_eq!((missing["state"].as_str(), missing["which"].as_str()), (Some("missing-ref"), Some("head")));
    let message = missing["message"].as_str().unwrap();
    assert!(message.contains("pr/42") && message.contains("fetch it first"), "{message}");

    for hostile in ["--output=out.txt", "-p", "main..feature", "HEAD~1", "main:a.txt"] {
        let refused = handler(&mut p, "compare", json!({ "base": hostile, "head": "feature" })).unwrap();
        assert_eq!((refused["state"].as_str(), refused["which"].as_str()), (Some("bad-ref"), Some("base")), "{hostile}");
    }
    assert!(!lab.ws().join("out.txt").exists());
    assert!(handler(&mut p, "compare", json!({ "base": "main" })).is_err());
    assert!(handler(&mut p, "compare", json!({ "base": "main", "head": "feature", "x": 1 })).is_err());
}

#[test]
fn compare_takes_a_remote_branch_of_the_name_and_tags_and_hashes() {
    let lab = pr_repo();
    let ws = lab.ws();
    let feature = sh(&ws, &["rev-parse", "feature"]);
    sh(&ws, &["update-ref", "refs/remotes/origin/pr-7", &feature]);
    sh(&ws, &["tag", "v1", "main~1"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "compare", json!({ "base": "v1", "head": "pr-7" })).unwrap();
    assert_eq!(answer["state"], "ok", "{answer}");
    assert_eq!(answer["head"]["via"], "origin/pr-7");
    assert_eq!(rows(&answer).len(), 3);
    let by_hash = handler(&mut p, "compare", json!({ "base": "main", "head": &feature[..10] })).unwrap();
    assert_eq!(by_hash["head"]["commit"], feature.as_str());
}

#[test]
fn compare_says_two_histories_have_no_merge_base() {
    let lab = pr_repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "--orphan", "lonely"]);
    sh(&ws, &["commit", "-q", "-m", "Alone"]);
    sh(&ws, &["checkout", "-q", "main"]);
    let answer = handler(&mut plugin(&lab), "compare", json!({ "base": "main", "head": "lonely" })).unwrap();
    assert_eq!(answer["state"], "no-merge-base");
}

#[test]
fn compare_file_gives_the_sides_ui_diff_reads_from_commits() {
    let lab = pr_repo();
    let mut p = plugin(&lab);
    let list = handler(&mut p, "compare", json!({ "base": "main", "head": "feature" })).unwrap();
    let (base, head) = (list["mergeBase"].as_str().unwrap().to_owned(), list["head"]["commit"].as_str().unwrap().to_owned());

    let file = handler(&mut p, "compare.file", json!({ "base": base, "head": head, "path": "a.txt" })).unwrap();
    assert_eq!(file["a"], json!({ "ref": "commit", "commit": base, "path": "a.txt", "size": 14 }));
    assert_eq!(file["b"]["ref"], "commit");
    assert_eq!((file["added"].as_u64(), file["removed"].as_u64(), file["tooLarge"].as_bool()), (Some(1), Some(0), Some(false)));

    let added = handler(&mut p, "compare.file", json!({ "base": base, "head": head, "path": "src/new.rs" })).unwrap();
    assert_eq!(added["a"]["ref"], "empty");
    let renamed = handler(&mut p, "compare.file", json!({ "base": base, "head": head, "path": "renamed.txt", "from": "old.txt" })).unwrap();
    assert_eq!((renamed["a"]["path"].as_str(), renamed["a"]["ref"].as_str(), renamed["from"].as_str()), (Some("old.txt"), Some("commit"), Some("old.txt")));

    let opened = handler(&mut p, "side.open", json!({ "path": "a.txt", "ref": "commit", "commit": head })).unwrap();
    assert_eq!(opened["text"], "one\ntwo\nthree\nfour\n");
    let version = opened["version"].as_str().unwrap();
    let read = handler(&mut p, "side.read", json!({ "path": "a.txt", "ref": "commit", "commit": head, "version": version, "from": 4, "to": 4 })).unwrap();
    assert_eq!(read["text"], "four");

    // Only full hashes: never a name or an option.
    assert!(handler(&mut p, "side.open", json!({ "path": "a.txt", "ref": "commit", "commit": "main" })).is_err());
    assert!(handler(&mut p, "side.open", json!({ "path": "a.txt", "ref": "commit" })).is_err());
    assert!(handler(&mut p, "compare.file", json!({ "base": "main", "head": head, "path": "a.txt" })).is_err());
    assert!(handler(&mut p, "compare.file", json!({ "base": base, "head": head, "path": "../x" })).is_err());
    assert!(handler(&mut p, "compare.file", json!({ "base": base, "head": head, "path": "a\nb" })).is_err());
}

#[test]
fn compare_file_says_too_large_and_whitespace_only() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "wide"]);
    write(&ws, "a.txt", "one  \ntwo\nthree\n");
    write(&ws, "big.txt", &"x\n".repeat(600 * 1024));
    sh(&ws, &["add", "."]);
    sh(&ws, &["commit", "-q", "-m", "Wide"]);
    let mut p = plugin(&lab);
    let list = handler(&mut p, "compare", json!({ "base": "main", "head": "wide" })).unwrap();
    let (base, head) = (list["mergeBase"].as_str().unwrap().to_owned(), list["head"]["commit"].as_str().unwrap().to_owned());
    let big = handler(&mut p, "compare.file", json!({ "base": base, "head": head, "path": "big.txt" })).unwrap();
    assert_eq!((big["tooLarge"].as_bool(), big["maxDiffKB"].as_u64()), (Some(true), Some(512)));
    let ws_only = handler(&mut p, "compare.file", json!({ "base": base, "head": head, "path": "a.txt", "whitespace": "ignore-change" })).unwrap();
    assert_eq!(ws_only["noChange"], true);
}

#[test]
fn compare_outside_a_repository_is_a_state() {
    let lab = TempDir::new();
    let answer = handler(&mut plugin(&lab), "compare", json!({ "base": "main", "head": "x" })).unwrap();
    assert_eq!(answer["state"], "not-repository");
}
