//! `review.ahead` (`review_ahead.rs`): the commits each branch has that the base has not, local and
//! remote-tracking alike, in one git call, against the base `compare` would take; a base the
//! repository has not answered `failed`, never a count, and an older git said plainly.

use serde_json::json;

use super::{handler, plugin, repo, sh, write};
use crate::review_ahead::{older_git, parse};

#[test]
fn each_branch_says_the_commits_the_base_has_not() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "topic"]);
    for n in 1..=2 {
        write(&ws, "t.txt", &format!("{n}\n"));
        sh(&ws, &["add", "-A"]);
        sh(&ws, &["commit", "-q", "-m", &format!("Topic {n}")]);
    }
    sh(&ws, &["checkout", "-q", "main"]);
    sh(&ws, &["update-ref", "refs/remotes/origin/topic", "topic~1"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "review.ahead", json!({ "base": "main" })).unwrap();
    assert_eq!(answer, json!({ "state": "ok", "base": "main", "ahead": { "main": 0, "topic": 2, "origin/topic": 1 } }));
    // Against the topic, main has nothing the topic lacks.
    assert_eq!(handler(&mut p, "review.ahead", json!({ "base": "topic" })).unwrap()["ahead"]["main"], 0);
}

#[test]
fn the_base_is_the_one_compare_takes_a_branch_before_a_tag_else_its_remote_tracking_branch() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["tag", "dev", "HEAD"]);
    sh(&ws, &["checkout", "-q", "-b", "topic"]);
    write(&ws, "t.txt", "1\n");
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Topic"]);
    // A branch `dev` at the topic, a tag `dev` before it: git alone takes the tag.
    sh(&ws, &["branch", "dev"]);
    sh(&ws, &["checkout", "-q", "main"]);
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "review.ahead", json!({ "base": "dev" })).unwrap()["ahead"]["topic"], 0);
    // A base there is only as `origin/<name>`.
    sh(&ws, &["update-ref", "refs/remotes/origin/release", "main"]);
    let answer = handler(&mut p, "review.ahead", json!({ "base": "release" })).unwrap();
    assert_eq!((answer["state"].as_str(), answer["base"].as_str(), answer["ahead"]["topic"].as_u64()), (Some("ok"), Some("release"), Some(1)), "{answer}");
}

#[test]
fn an_older_git_is_said_plainly_never_in_its_own_words() {
    assert!(older_git("fatal: unknown field name: ahead-behind:0123abc"));
    assert!(!older_git("fatal: not a git repository"));
}

#[test]
fn a_base_that_cannot_be_counted_against_is_said_failed() {
    let lab = repo();
    let mut p = plugin(&lab);
    for base in ["no-such-branch", "a)b"] {
        let answer = handler(&mut p, "review.ahead", json!({ "base": base })).unwrap();
        assert_eq!(answer["state"], "failed", "{base}: {answer}");
        assert!(answer["ahead"].is_null(), "{answer}");
    }
    assert!(handler(&mut p, "review.ahead", json!({ "base": "no-such-branch" })).unwrap()["message"].as_str().unwrap().contains("not in this repository"));
    assert!(handler(&mut p, "review.ahead", json!({ "base": "main", "x": 1 })).is_err(), "it takes base alone");
    assert!(handler(&mut p, "review.ahead", json!({ "base": "a..b" })).is_err(), "a revision is no base");
}

#[test]
fn a_local_branch_keeps_its_name_over_a_remote_ref_spelled_the_same() {
    let text = "refs/heads/origin/x 3 0\nrefs/remotes/origin/x 1 0\nrefs/tags/v1 5 0\nbroken line\nrefs/heads/y z 0\n";
    assert_eq!(serde_json::Value::Object(parse(text)), json!({ "origin/x": 3 }));
}
