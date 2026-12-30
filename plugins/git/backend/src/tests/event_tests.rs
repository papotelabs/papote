//! The Activity events Git reports (`events.rs`, `observe.rs`): which kinds, what data they carry,
//! the conversation they name, and that one pull request merge is one event however often the
//! Pull requests panel refreshes. The host keeps what the plugin reports (`tests::events`).

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::finish_tests::{end, lab, worktree};
use super::github_api::{answer, rig};
use super::push_tests::{bare, github, with_github};
use super::{call, call_meta, events, handler, plugin, sh, write};
use crate::events::pushed_range;

fn kinds(list: &[Value]) -> Vec<&str> {
    list.iter().map(|e| e["kind"].as_str().unwrap()).collect()
}

#[test]
fn a_commit_is_reported_with_its_hash_branch_subject_and_conversation() {
    let lab = lab();
    let mut p = plugin(&lab);
    write(&lab.ws(), "b.txt", "new\n");
    call(&mut p, "stage", json!({ "all": true })).unwrap();
    assert!(events().is_empty(), "staging is no news");
    let meta = json!({ "papote/conversation": { "id": "c_01ABC", "title": "Fix" } });
    call_meta(&mut p, "commit", json!({ "message": "Add b\n\nlong why" }), meta).unwrap();
    let got = events();
    assert_eq!(kinds(&got), ["commit"], "{got:?}");
    let hash = sh(&lab.ws(), &["rev-parse", "--short=7", "HEAD"]);
    assert_eq!(got[0]["data"], json!({ "hash": hash, "branch": "main", "subject": "Add b", "amended": false }));
    assert_eq!(got[0]["conversation"], "c_01ABC");
    assert!(got[0]["summary"].as_str().unwrap().contains("Add b"));

    // From the pane: no conversation is named, and a commit refused is no event.
    write(&lab.ws(), "c.txt", "new\n");
    handler(&mut p, "stage", json!({ "all": true })).unwrap();
    assert_eq!(handler(&mut p, "commit", json!({ "message": "  " })).unwrap()["ok"], false);
    assert!(events().is_empty());
    handler(&mut p, "commit", json!({ "message": "Add c" })).unwrap();
    let got = events();
    assert_eq!((kinds(&got), got[0].get("conversation")), (vec!["commit"], None));
}

#[test]
fn a_push_and_a_fetch_are_reported_when_they_moved_something() {
    let lab = with_github();
    let ws = lab.ws();
    let mut p = github(&lab);
    handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    let got = events();
    assert_eq!(kinds(&got), ["push"], "{got:?}");
    assert_eq!(got[0]["data"]["newBranch"], true);
    assert_eq!((&got[0]["data"]["remote"], &got[0]["data"]["branch"], &got[0]["data"]["from"]), (&json!("origin"), &json!("main"), &Value::Null));

    handler(&mut p, "push", json!({})).unwrap();
    assert!(events().is_empty(), "a push of nothing is no news");
    commit(&ws, "a.txt", "two\n", "Two");
    commit(&ws, "a.txt", "three\n", "Three");
    handler(&mut p, "push", json!({})).unwrap();
    let got = events();
    assert_eq!(kinds(&got), ["push"]);
    assert_eq!((&got[0]["data"]["commits"], &got[0]["data"]["newBranch"]), (&json!(2), &json!(false)));
    let to = sh(&ws, &["rev-parse", "--short=7", "HEAD"]);
    assert!(got[0]["data"]["to"].as_str().unwrap().starts_with(&to[..4]), "{got:?}");

    assert_eq!(handler(&mut p, "fetch", json!({})).unwrap()["ok"], true);
    assert!(events().is_empty(), "a fetch that moved nothing is no news");
    sh(&ws, &["push", "-q", bare(&lab).to_str().unwrap(), "main:extra"]);
    handler(&mut p, "fetch", json!({})).unwrap();
    let got = events();
    assert_eq!(kinds(&got), ["fetch"], "{got:?}");
    assert_eq!((&got[0]["data"]["remote"], &got[0]["data"]["new"], &got[0]["data"]["refs"]), (&json!("origin"), &json!(1), &json!(1)));
}

#[test]
fn the_push_range_is_read_from_the_porcelain_summary() {
    assert_eq!(pushed_range(" \trefs/heads/a:refs/heads/a\tabc1234..def5678\nDone"), Some(("abc1234".to_owned(), "def5678".to_owned())));
    assert_eq!(pushed_range("+\trefs/heads/a:refs/heads/a\tabc1234...def5678 (forced update)"), Some(("abc1234".to_owned(), "def5678".to_owned())));
    assert_eq!(pushed_range("*\trefs/heads/a:refs/heads/a\t[new branch]"), None);
    assert_eq!(pushed_range("=\trefs/heads/a:refs/heads/a\t[up to date]"), None);
    assert_eq!(pushed_range("To x\n !\trefs/heads/a:refs/heads/a\txyz..abc"), None);
}

#[test]
fn branches_and_worktrees_are_reported_when_made_and_ended() {
    let lab = lab();
    let mut p = plugin(&lab);
    handler(&mut p, "branch.create", json!({ "name": "topic" })).unwrap();
    let got = events();
    assert_eq!(kinds(&got), ["branch.created"], "{got:?}");
    assert_eq!(got[0]["data"]["branch"], "topic");
    handler(&mut p, "branch.create", json!({ "name": "topic" })).unwrap();
    assert!(events().is_empty(), "a refused branch is no news");

    worktree(&mut p, &lab);
    let got = events();
    assert_eq!(kinds(&got), ["worktree.created"], "{got:?}");
    assert_eq!((&got[0]["data"]["slug"], &got[0]["data"]["branch"], &got[0]["conversation"]), (&json!("fix"), &json!("papote/fix"), &json!("c_1")));
    end(&mut p, "discard", json!({ "understand": true }));
    let got = events();
    assert_eq!(kinds(&got), ["branch.deleted", "worktree.removed"], "{got:?}");
    assert_eq!((&got[1]["data"]["how"], &got[1]["conversation"], &got[0]["data"]["branch"]), (&json!("discarded"), &json!("c_1"), &json!("papote/fix")));
}

#[test]
fn opening_a_pull_request_reports_the_push_the_pull_request_and_its_auto_merge() {
    let lab = super::pull_request_tests::with_fix();
    let fix = super::pull_request_tests::sha(&lab, "fix");
    let created = answer(
        201,
        json!({ "number": 12, "html_url": "https://github.com/ada/x/pull/12", "draft": false, "node_id": "PR_abc", "base": { "ref": "main" }, "head": { "ref": "fix", "sha": fix } }),
    );
    let enabled =
        answer(200, json!({ "data": { "enablePullRequestAutoMerge": { "pullRequest": { "autoMergeRequest": { "enabledAt": "2026-01-01T00:00:00Z" } } } } }));
    let (mut p, _, _) = rig(&lab, false, vec![answer(200, json!({ "default_branch": "main" })), created, enabled]);
    let meta = json!({ "papote/conversation": { "id": "c_01ABC", "title": "Fix" } });
    call_meta(&mut p, "create_pull_request", json!({ "title": "Fix the build" }), meta).unwrap();
    let got = events();
    assert_eq!(kinds(&got), ["push", "pull-request.opened", "pull-request.auto-merge"], "{got:?}");
    let data = json!({ "repo": "ada/x", "number": 12, "url": "https://github.com/ada/x/pull/12", "title": "Fix the build", "base": "main", "head": "fix", "draft": false });
    assert_eq!((&got[1]["data"], &got[2]["data"]), (&data, &data));
    assert_eq!((&got[1]["conversation"], &got[2]["target"]), (&json!("c_01ABC"), &json!("https://github.com/ada/x/pull/12")));
}

fn node(number: u64, checks: &str) -> Value {
    let rollup = if checks.is_empty() { Value::Null } else { json!({ "state": checks }) };
    json!({
        "number": number, "title": format!("PR {number}"), "url": format!("https://github.com/ada/x/pull/{number}"), "isDraft": false,
        "baseRefName": "main", "headRefName": format!("fix-{number}"), "headRefOid": format!("{number:040x}"), "author": { "login": "ada" },
        "commits": { "nodes": [{ "commit": { "statusCheckRollup": rollup } }] }, "reviewThreads": { "totalCount": 0, "nodes": [] },
    })
}

fn list(nodes: &[Value]) -> Result<crate::host::HttpResponse, String> {
    answer(200, json!({ "data": { "repository": { "pullRequests": { "totalCount": nodes.len(), "nodes": nodes } } } }))
}

#[test]
fn the_pull_requests_panel_reports_what_it_sees_new_once() {
    let lab = with_github();
    let closed = answer(
        200,
        json!({ "state": "closed", "merged": true, "title": "PR 1", "html_url": "https://github.com/ada/x/pull/1", "base": { "ref": "main" }, "head": { "ref": "fix-1" } }),
    );
    let answers = vec![
        list(&[node(1, "PENDING")]),
        list(&[node(2, ""), node(1, "SUCCESS")]),
        list(&[node(2, ""), node(1, "SUCCESS")]),
        list(&[node(2, "FAILURE")]),
        closed,
        list(&[node(2, "FAILURE")]),
    ];
    let (mut p, seen, _) = rig(&lab, false, answers);
    let refresh = |p: &mut super::Rig| {
        assert_eq!(handler(p, "pulls.summary", json!({})).unwrap()["state"], "ok");
        events()
    };
    assert!(refresh(&mut p).is_empty(), "the first sight only records what is open");
    let got = refresh(&mut p);
    assert_eq!(kinds(&got), ["pull-request.opened", "checks.completed"], "{got:?}");
    assert_eq!((&got[0]["data"]["number"], &got[0]["data"]["base"], &got[0]["data"]["head"]), (&json!(2), &json!("main"), &json!("fix-2")));
    let data = &got[1]["data"];
    assert_eq!((&data["number"], &data["conclusion"], data["sha"].as_str().map(str::len)), (&json!(1), &json!("success"), Some(40)));
    assert!(refresh(&mut p).is_empty(), "the same list again is no news");

    // Pull request 1 left the list: GitHub says it was merged, once.
    let got = refresh(&mut p);
    assert_eq!(kinds(&got), ["checks.completed", "pull-request.merged"], "{got:?}");
    assert_eq!((&got[0]["data"]["conclusion"], &got[1]["data"]["number"], &got[1]["data"]["title"]), (&json!("failure"), &json!(1), &json!("PR 1")));
    assert!(refresh(&mut p).is_empty());
    assert_eq!(seen.borrow().len(), 6, "one request per refresh and one for the pull request that left");
    assert!(seen.borrow()[4].url.ends_with("/pulls/1"), "{:?}", seen.borrow()[4].url);
}

#[test]
fn a_restart_does_not_replay_what_was_reported() {
    let lab = with_github();
    let (mut p, _, _) = rig(&lab, false, vec![list(&[node(1, "SUCCESS")]), list(&[node(1, "SUCCESS"), node(2, "")])]);
    handler(&mut p, "pulls.summary", json!({})).unwrap();
    handler(&mut p, "pulls.summary", json!({})).unwrap();
    assert_eq!(kinds(&events()), ["pull-request.opened"]);
    // A new component over the same data folder: nothing is reported again.
    let (mut again, _, _) = rig(&lab, false, vec![list(&[node(1, "SUCCESS"), node(2, "")])]);
    handler(&mut again, "pulls.summary", json!({})).unwrap();
    assert!(events().is_empty());
}
