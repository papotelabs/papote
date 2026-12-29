//! A pull request reviewed against a base the person chose (`source.base`) instead of its own:
//! its head stays the commit fetched into `refs/papote/review/pr-<n>`, whatever branch name GitHub
//! gives it. A fork's branch the repository lacks, or a local branch of the same name holding other
//! work, is never what is reviewed. GitHub's answer is scripted and its remote is a bare folder
//! (`github_api.rs`), as in `pull_request_tests.rs`.

use serde_json::{Value, json};

use super::github_api::{answer, rig};
use super::push_tests::{bare, with_github};
use super::{Rig, TempDir, handler, sh, write};
use crate::host::HttpResponse;
use crate::review::{Source, parse_source, pull_refs};

/// GitHub's pull request #12: from the fork's branch `fix` into `main`.
fn pull_12() -> Result<HttpResponse, String> {
    answer(200, json!({ "number": 12, "title": "Fix", "user": { "login": "bob" }, "head": { "ref": "fix" }, "base": { "ref": "main" } }))
}

/// `dev` stays at the first commit; `main` moves on with m.txt; the fork's work, from `main`, is on
/// the remote as `refs/pull/12/head` alone. With `local_fix`, a local branch `fix` holds other work.
fn lab(local_fix: bool) -> TempDir {
    let lab = with_github();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "dev"]);
    write(&ws, "m.txt", "main moves on\n");
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Main moves on"]);
    sh(&ws, &["checkout", "-q", "-b", "fork"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfork\n");
    write(&ws, "f.txt", "fork\n");
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Fork"]);
    let remote = bare(&lab).display().to_string();
    sh(&ws, &["push", "-q", &remote, "main", "fork:refs/pull/12/head"]);
    sh(&ws, &["checkout", "-q", "main"]);
    sh(&ws, &["branch", "-q", "-D", "fork"]);
    if local_fix {
        sh(&ws, &["checkout", "-q", "-b", "fix", "dev"]);
        write(&ws, "l.txt", "local work\n");
        sh(&ws, &["add", "-A"]);
        sh(&ws, &["commit", "-q", "-m", "Local fix"]);
        sh(&ws, &["checkout", "-q", "main"]);
    }
    lab
}

fn paths(answer: &Value) -> Vec<String> {
    answer["files"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|f| format!("{}:{}", f["path"].as_str().unwrap_or_default(), f["review"].as_str().unwrap_or_default()))
        .collect()
}

fn open(p: &mut Rig, source: &Value) -> Value {
    handler(p, "review.open", json!({ "source": source })).unwrap()
}

/// Opens #12 on its own base, then on `dev`: open, file and mark all read the fetched commit.
fn reviewed_against_dev(local_fix: bool) {
    let lab = lab(local_fix);
    let ws = lab.ws();
    let (mut p, _, _) = rig(&lab, false, vec![pull_12(), pull_12(), pull_12(), pull_12()]);
    let own = json!({ "kind": "pr", "number": 12 });
    let chosen = json!({ "kind": "pr", "number": 12, "base": "dev" });

    let first = open(&mut p, &own);
    assert_eq!((first["state"].clone(), first["key"].clone(), first["base"]["ref"].clone()), (json!("ok"), json!("pr:12"), json!("main")), "{first}");
    assert_eq!(paths(&first), ["a.txt:unreviewed", "f.txt:unreviewed"]);

    let (head_ref, _) = pull_refs(12);
    let head = sh(&ws, &["rev-parse", &head_ref]);
    let merge_base = sh(&ws, &["merge-base", "dev", &head_ref]);
    let a = open(&mut p, &chosen);
    assert_eq!(a["state"], "ok", "{a}");
    // The base is the one chosen; the head is still the pull request's, named as GitHub names it.
    assert_eq!(
        (a["key"].clone(), a["base"]["ref"].clone(), a["head"]["ref"].clone(), a["pull"]["number"].clone()),
        (json!("pr:12:dev"), json!("dev"), json!("fix"), json!(12))
    );
    assert_eq!(a["mergeBase"], merge_base.as_str());
    assert_eq!(paths(&a), ["a.txt:unreviewed", "f.txt:unreviewed", "m.txt:unreviewed"], "the fork's commit from dev, never a local fix: {a}");

    let file = handler(&mut p, "review.file", json!({ "source": chosen, "path": "a.txt" })).unwrap();
    assert_eq!((file["head"].clone(), file["base"].clone()), (json!(head), json!(merge_base)), "{file}");
    assert_eq!(file["review"], "unreviewed");

    let marked = handler(&mut p, "review.mark", json!({ "source": chosen, "path": "a.txt", "reviewed": true })).unwrap();
    assert_eq!((marked["key"].clone(), marked["review"].clone()), (json!("pr:12:dev"), json!("reviewed")), "{marked}");
    let blob = format!("{head_ref}:a.txt");
    assert_eq!(marked["id"], sh(&ws, &["rev-parse", &blob]).as_str());
    assert_eq!(paths(&open(&mut p, &chosen))[0], "a.txt:reviewed");
    // The pull request on its own base keeps marks of its own.
    assert_eq!(paths(&open(&mut p, &own))[0], "a.txt:unreviewed");
}

#[test]
fn a_fork_reviewed_against_another_base_reads_its_fetched_commit() {
    reviewed_against_dev(false);
}

#[test]
fn a_pull_request_whose_branch_name_is_also_a_local_branch_reads_its_own_commit_against_another_base() {
    reviewed_against_dev(true);
}

#[test]
fn a_pull_requests_base_is_checked_as_a_ref_name() {
    let parsed = parse_source(&json!({ "kind": "pr", "number": 12, "base": "origin/dev" }));
    assert!(parsed.is_ok() && parsed != parse_source(&json!({ "kind": "pr", "number": 12 })), "{parsed:?}");
    assert_eq!(parsed, Ok(Source::Pull { number: 12, remote: None, base: Some("origin/dev".to_owned()) }));
    for bad in [json!("--output=x"), json!(""), json!(3), json!("a b")] {
        assert!(parse_source(&json!({ "kind": "pr", "number": 12, "base": bad })).is_err(), "{bad}");
    }
}
