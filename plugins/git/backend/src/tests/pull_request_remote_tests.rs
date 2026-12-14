//! `create_pull_request` against the remote as it is now, not as the tracking branch remembers it
//! (`git ls-remote`), and the push bound to the target the tool checked (`edit::Bound`). The rig
//! is `pull_request_tests.rs`'s: a bare folder stands in for github.com, GitHub's API is scripted.

use serde_json::json;

use super::branch_tests::commit;
use super::pull_request_tests::{notices, opened, reason, rig, rig_on, sha, with_fix};
use super::push_tests::{bare, redirected};
use super::{call, handler, sh};
use crate::edit::{self, Bound, PushArgs};
use crate::git::{Git, Repo};

/// The bare folder's path as git takes it in an argument.
fn bare_path(lab: &super::TempDir) -> String {
    bare(lab).display().to_string().replace('\\', "/")
}

#[test]
fn a_branch_the_remote_lost_is_pushed_again_though_its_tracking_branch_says_it_is_there() {
    let lab = with_fix();
    let fix = sha(&lab, "fix");
    let (mut p, seen, runs) = rig(&lab, false, vec![opened(5, "main", "fix", false, &fix)]);
    assert_eq!(handler(&mut p, "push", json!({ "setUpstream": true })).unwrap()["ok"], true);
    // Deleted on GitHub; refs/remotes/origin/fix still names the commit.
    sh(&bare(&lab), &["branch", "-q", "-D", "fix"]);
    assert_eq!(sha(&lab, "refs/remotes/origin/fix"), fix);
    runs.borrow_mut().clear();
    let made = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap();
    assert_eq!((made["number"].as_u64(), made["pushed"].as_bool(), made["commit"].as_str()), (Some(5), Some(true), Some(fix.as_str())), "{made}");
    assert!(made.get("warning").is_none(), "{made}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "fix"]), fix);
    let runs = runs.borrow();
    assert!(runs.len() == 2 && runs[0].args.contains(&"ls-remote".to_owned()) && runs[1].args.contains(&"push".to_owned()), "{runs:?}");
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn a_remote_branch_at_an_older_commit_is_pushed_though_the_tracking_branch_is_up_to_date() {
    let lab = with_fix();
    let ws = lab.ws();
    let (mut p, _, _) = rig(&lab, false, Vec::new());
    assert_eq!(handler(&mut p, "push", json!({ "setUpstream": true })).unwrap()["ok"], true);
    let older = sha(&lab, "fix");
    commit(&ws, "a.txt", "fixed more\n", "More");
    let newer = sha(&lab, "fix");
    // A tracking branch that says the remote has the new commit, which it does not.
    sh(&ws, &["update-ref", "refs/remotes/origin/fix", &newer]);
    assert_eq!(sh(&bare(&lab), &["rev-parse", "fix"]), older);
    // A plugin of its own, for GitHub's answer names the new commit.
    let (mut p2, seen, _) = rig(&lab, false, vec![opened(6, "main", "fix", false, &newer)]);
    let made = call(&mut p2, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap();
    assert_eq!((made["pushed"].as_bool(), made["commit"].as_str()), (Some(true), Some(newer.as_str())), "{made}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "fix"]), newer);
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn a_remote_ahead_of_the_branch_is_never_forced_and_github_is_not_asked() {
    let lab = with_fix();
    let ws = lab.ws();
    let (mut p, seen, _) = rig(&lab, false, Vec::new());
    assert_eq!(handler(&mut p, "push", json!({ "setUpstream": true })).unwrap()["ok"], true);
    // Someone else's commit on the remote branch; the local branch and its tracking branch agree.
    commit(&ws, "b.txt", "theirs\n", "Theirs");
    sh(&ws, &["push", "-q", &bare_path(&lab), "fix:fix"]);
    let theirs = sha(&lab, "fix");
    sh(&ws, &["reset", "-q", "--hard", "HEAD~1"]);
    sh(&ws, &["update-ref", "refs/remotes/origin/fix", "HEAD"]);
    let before = notices(&mut p, "changes");
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.starts_with("rejected:") && error.contains("never forces"), "{error}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "fix"]), theirs);
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
    assert_eq!(notices(&mut p, "changes"), before);
}

#[test]
fn a_remote_that_cannot_be_read_is_the_tools_refusal_and_nothing_is_pushed() {
    let lab = with_fix();
    let (mut p, _, _) = rig(&lab, false, Vec::new());
    assert_eq!(handler(&mut p, "push", json!({ "setUpstream": true })).unwrap()["ok"], true);
    // A strict host refuses the local folder that stands in for github.com, as for a push.
    let (mut strict, seen, runs) = rig(&lab, true, Vec::new());
    let error = call(&mut strict, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.contains("transport 'file' not allowed"), "{error}");
    assert!(runs.borrow().iter().all(|r| !r.args.contains(&"push".to_owned())), "{:?}", runs.borrow());
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_push_that_one_url_took_before_another_failed_is_refused_and_the_views_read_again() {
    let lab = with_fix();
    let ws = lab.ws();
    // Two push URLs of one repository: the first reaches the bare folder, the second a folder
    // that is not there.
    sh(&ws, &["remote", "set-url", "--add", "--push", "origin", "https://github.com/ada/x.git"]);
    sh(&ws, &["remote", "set-url", "--add", "--push", "origin", "https://github.com/ada/x/"]);
    let (mut inner, runs) = redirected(&lab, false, false);
    let lost = lab.path().join("lost.git").display().to_string().replace('\\', "/");
    inner.extra = vec!["-c".to_owned(), format!("url.{lost}/.insteadOf=https://github.com/ada/x/")];
    let (mut p, seen, _) = rig_on(inner, runs, Vec::new());
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.contains("Some push URLs of origin took fix"), "{error}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "fix"]), sha(&lab, "fix"));
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
    // The remote changed though the tool refused: the views read again.
    assert_eq!((notices(&mut p, "changes"), notices(&mut p, "branch")), (1, 1));
}

#[test]
fn a_bound_push_goes_to_the_branch_it_was_given_and_never_where_the_urls_changed() {
    let lab = with_fix();
    let (mut host, runs) = redirected(&lab, false, false);
    let mut git = Git::new(&mut host, "/workspace", Vec::new(), 30_000);
    let repo = Repo { top: String::new(), git_dir: String::new(), unborn: false, head: None };
    let checked = vec!["https://github.com/ada/x.git".to_owned()];
    let elsewhere = vec!["https://github.com/bob/x.git".to_owned()];

    let args = PushArgs { remote: Some("origin"), branch: Some("fix"), set_upstream: false, bound: Some(Bound { to: "refs/heads/review", urls: &elsewhere }) };
    let answer = edit::push(&mut git, &repo, &args).unwrap();
    assert_eq!(reason(&answer), "remote-changed");
    assert!(runs.borrow().is_empty(), "nothing was pushed: {:?}", runs.borrow());

    let args = PushArgs { bound: Some(Bound { to: "refs/heads/review", urls: &checked }), ..args };
    let answer = edit::push(&mut git, &repo, &args).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["ref"].as_str()), (Some(true), Some("refs/heads/review")), "{answer}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "review"]), sha(&lab, "fix"));
    assert_eq!(sh(&bare(&lab), &["branch", "--list", "fix"]), "");
}
