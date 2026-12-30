//! The pull request as an item on its conversation (`pr_meta.rs`): attached by
//! `create_pull_request` (End → pull request: `finish_pr_meta_tests.rs`), refreshed by the Pull
//! requests panel's read (the sweep: `pr_states_tests.rs`), and **Show changes**.
//! The core is the scripted one of `github_api.rs`: each `conversation.*` request is kept.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{Value, json};

use super::github_api::{Core, CoreLog, rig_core};
use super::pull_request_tests::{answer, opened, sha, with_fix};
use super::push_tests::redirected;
use super::{Rig, TempDir, call, handler, sh};
use crate::pr_meta;

fn core(replies: Vec<Result<Value, String>>) -> Core {
    Rc::new(RefCell::new(CoreLog { asked: Vec::new(), replies: replies.into() }))
}

fn rig_with(lab: &TempDir, answers: Vec<Result<crate::host::HttpResponse, String>>, core: &Core) -> Rig {
    let (inner, runs) = redirected(lab, false, false);
    rig_core(inner, runs, answers, Some(core.clone())).0
}

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../plugin.json")).unwrap()
}

#[test]
fn an_opened_pull_request_is_attached_to_the_conversation_as_an_item() {
    let lab = with_fix();
    let fix = sha(&lab, "fix");
    let core = core(vec![]);
    let mut p = rig_with(&lab, vec![opened(12, "main", "fix", false, &fix)], &core);
    let made = call(&mut p, "create_pull_request", json!({ "title": "Fix the build", "base": "main" })).unwrap();
    assert_eq!(made["number"], 12);
    assert!(made.get("conversationItem").is_none(), "{made}");
    let asked = core.borrow().asked.clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].0, "conversation.meta.set");
    let item = &asked[0].1["item"];
    assert_eq!(
        item,
        &json!({
            "key": "pr:ada/x#12", "kind": "pull-request", "label": "#12", "state": "open",
            "url": "https://github.com/ada/x/pull/12", "title": "Fix the build",
            "data": { "number": 12, "repo": "ada/x", "head": "fix", "base": "main", "remote": "origin", "branch": "fix" },
            "actions": [{ "id": "show-changes", "label": "Show changes", "command": "show-pr-changes" }],
        })
    );
    // The owner is the core's to say: never sent. And no conversation is named: the core takes the
    // one whose tool call is served.
    assert!(item.get("plugin").is_none() && asked[0].1.get("conversation").is_none());
}

#[test]
fn a_draft_is_attached_as_a_draft_and_the_action_names_a_declared_command() {
    let lab = with_fix();
    let fix = sha(&lab, "fix");
    let core = core(vec![]);
    let mut p = rig_with(&lab, vec![opened(3, "main", "fix", true, &fix)], &core);
    call(&mut p, "create_pull_request", json!({ "title": "WIP", "base": "main", "draft": true })).unwrap();
    assert_eq!(core.borrow().asked[0].1["item"]["state"], "draft");
    let command = core.borrow().asked[0].1["item"]["actions"][0]["command"].clone();
    let commands = manifest()["contribute"]["shell.command"].clone();
    let entry = commands.as_array().unwrap().iter().find(|c| c["id"] == command).expect("declared by the manifest");
    assert_eq!(entry["handler"], pr_meta::SHOW);
}

#[test]
fn a_pull_request_found_open_already_is_attached_too() {
    let lab = with_fix();
    let exists = json!({ "message": "Validation Failed", "errors": [{ "message": "A pull request already exists for ada:fix." }] });
    let listed = json!([{ "number": 7, "title": "Already here", "draft": true, "html_url": "https://github.com/ada/x/pull/7", "head": { "ref": "fix", "label": "ada:fix" }, "base": { "ref": "main" } }]);
    let core = core(vec![]);
    let mut p = rig_with(&lab, vec![answer(422, exists), answer(200, listed)], &core);
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.starts_with("exists:"), "{error}");
    let asked = core.borrow().asked.clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let item = &asked[0].1["item"];
    assert_eq!((&item["key"], &item["state"], &item["title"]), (&json!("pr:ada/x#7"), &json!("draft"), &json!("Already here")));
}

#[test]
fn a_core_that_refuses_does_not_fail_the_tool_and_says_so() {
    let lab = with_fix();
    let fix = sha(&lab, "fix");
    let core = core(vec![Err("conversation.meta.set: the conversation can hold at most 10 items of this plugin: remove one first".to_owned())]);
    let mut p = rig_with(&lab, vec![opened(12, "main", "fix", false, &fix)], &core);
    let made = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap();
    assert_eq!(made["ok"], true);
    assert_eq!(made["conversationItem"]["attached"], false);
    assert!(made["conversationItem"]["reason"].as_str().unwrap().contains("at most 10"), "{made}");
}

fn row(number: u64, draft: bool) -> Value {
    json!({ "number": number, "title": "t", "url": format!("https://github.com/ada/x/pull/{number}"), "isDraft": draft,
            "author": { "login": "a" }, "commits": { "nodes": [] }, "reviewThreads": { "totalCount": 0, "nodes": [] } })
}

fn listed_item(conversation: &str, number: u64, state: &str) -> Value {
    json!({ "conversation": conversation, "item": {
        "plugin": "git", "key": format!("pr:ada/x#{number}"), "kind": "pull-request", "label": format!("#{number}"), "state": state,
        "data": { "number": number, "repo": "ada/x", "head": "fix", "base": "main" } } })
}

#[test]
fn the_panels_read_moves_the_items_along_with_the_pull_requests() {
    let lab = with_fix();
    let graph = answer(200, json!({ "data": { "repository": { "pullRequests": { "totalCount": 1, "nodes": [row(8, false)] } } } }));
    // #7 is not open any more: GitHub says it was merged. #8 is open, no longer a draft. #9 is
    // another repository's. #10 is merged already: not looked at.
    let merged = answer(200, json!({ "data": { "repository": { "p7": { "state": "MERGED", "isDraft": false, "merged": true } } } }));
    let mut other = listed_item("c_3", 9, "open");
    other["item"]["data"]["repo"] = json!("bob/y");
    let list = json!({ "items": [listed_item("c_1", 7, "open"), listed_item("c_2", 8, "draft"), other, listed_item("c_4", 10, "merged")] });
    let core = core(vec![Ok(list)]);
    let mut p = rig_with(&lab, vec![graph, merged], &core);
    let summary = handler(&mut p, "pulls.summary", json!({})).unwrap();
    assert_eq!(summary["state"], "ok", "{summary}");
    let asked = core.borrow().asked.clone();
    assert_eq!(asked[0], ("conversation.meta.list".to_owned(), json!({ "kind": "pull-request" })));
    let sets: Vec<(&Value, &Value)> = asked[1..]
        .iter()
        .map(|(m, params)| {
            assert_eq!(m, "conversation.meta.set");
            (&params["conversation"], &params["item"]["state"])
        })
        .collect();
    assert_eq!(sets, [(&json!("c_1"), &json!("merged")), (&json!("c_2"), &json!("open"))]);
    // The item goes back as it was, minus its owner, which the core never takes from the plugin.
    let first = &asked[1].1["item"];
    assert!(first.get("plugin").is_none());
    assert_eq!((&first["key"], &first["data"]["number"]), (&json!("pr:ada/x#7"), &json!(7)));
}

#[test]
fn the_pull_requests_the_list_lacks_are_read_in_one_request() {
    let lab = with_fix();
    let graph = answer(200, json!({ "data": { "repository": { "pullRequests": { "totalCount": 0, "nodes": [] } } } }));
    let closed: serde_json::Map<String, Value> = (1..=8).map(|n| (format!("p{n}"), json!({ "state": "CLOSED", "isDraft": false, "merged": false }))).collect();
    let items: Vec<Value> = (1..=8).map(|n| listed_item(&format!("c_{n}"), n, "open")).collect();
    let core = core(vec![Ok(json!({ "items": items }))]);
    let (inner, runs) = redirected(&lab, false, false);
    let (mut p, seen, _) = rig_core(inner, runs, vec![graph, answer(200, json!({ "data": { "repository": closed } }))], Some(core.clone()));
    handler(&mut p, "pulls.summary", json!({})).unwrap();
    let sets = core.borrow().asked.iter().filter(|(m, params)| m == "conversation.meta.set" && params["item"]["state"] == "closed").count();
    assert_eq!(sets, 8);
    // The panel's list, then one request for the eight: never one request each.
    let seen = seen.borrow();
    assert_eq!(seen.len(), 2);
    let query = seen[1].json.as_ref().unwrap()["query"].as_str().unwrap();
    assert!((1..=8).all(|n| query.contains(&format!("p{n}:pullRequest(number:{n})"))), "{query}");
}

#[test]
fn a_failed_read_keeps_the_state() {
    let lab = with_fix();
    let graph = answer(200, json!({ "data": { "repository": { "pullRequests": { "totalCount": 0, "nodes": [] } } } }));
    for refused in [
        answer(502, json!({})),
        Err("timed out".to_owned()),
        answer(200, json!({ "data": { "repository": { "p7": null } }, "errors": [{ "type": "NOT_FOUND" }] })),
    ] {
        let core = core(vec![Ok(json!({ "items": [listed_item("c_1", 7, "open")] }))]);
        let mut p = rig_with(&lab, vec![graph.clone(), refused], &core);
        handler(&mut p, "pulls.summary", json!({})).unwrap();
        let sets = core.borrow().asked.iter().filter(|(m, _)| m == "conversation.meta.set").count();
        assert_eq!(sets, 0, "unknown is not closed");
    }
}

#[test]
fn a_host_without_conversations_leaves_the_panel_alone() {
    let lab = with_fix();
    let graph = answer(200, json!({ "data": { "repository": { "pullRequests": { "totalCount": 0, "nodes": [] } } } }));
    let (inner, runs) = redirected(&lab, false, false);
    let (mut p, seen, _) = rig_core(inner, runs, vec![graph], None);
    let summary = handler(&mut p, "pulls.summary", json!({})).unwrap();
    assert_eq!(summary["state"], "ok");
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn show_changes_opens_the_review_on_the_head_against_the_base() {
    let lab = with_fix();
    let (inner, runs) = redirected(&lab, false, false);
    let (mut p, _, _) = rig_core(inner, runs, vec![], None);
    let data = json!({ "number": 12, "repo": "ada/x", "head": "fix", "base": "main" });
    for params in [json!({ "item": { "key": "k", "data": data } }), json!({ "data": data })] {
        let answer = handler(&mut p, pr_meta::SHOW, params).unwrap();
        let route = &answer["route"];
        assert_eq!((&route["tab"], &route["pane"]), (&json!("git"), &json!("review")), "{answer}");
        assert_eq!(route["query"]["kind"], "branches", "{answer}");
    }
    // The same as git.show_changes with show: branch gives.
    let shown = call(&mut p, "show_changes", json!({ "show": "branch", "head": "fix", "base": "main" })).unwrap();
    assert_eq!((&shown["base"], &shown["head"]), (&json!("main"), &json!("fix")), "{shown}");
}

/// The head Show changes compares, as the route names it.
fn shown_head(p: &mut Rig, data: Value) -> Result<Value, String> {
    handler(p, pr_meta::SHOW, json!({ "data": data })).map(|answer| answer["route"]["query"]["head"].clone())
}

/// `fix` was pushed as `published`, and an unrelated local branch is named `published` too: the
/// pull request's head is the remote's, never that branch.
#[test]
fn show_changes_compares_the_remotes_head_not_a_local_branch_of_the_same_name() {
    let lab = with_fix();
    let ws = lab.ws();
    sh(&ws, &["update-ref", "refs/remotes/origin/published", "fix"]);
    sh(&ws, &["branch", "published", "main"]);
    let (inner, runs) = redirected(&lab, false, false);
    let (mut p, _, _) = rig_core(inner, runs, vec![], None);
    let data = json!({ "number": 12, "repo": "ada/x", "head": "published", "base": "main", "remote": "origin", "branch": "fix" });
    assert_eq!(shown_head(&mut p, data), Ok(json!("refs/remotes/origin/published")));
    // An item kept before the remote was: the one remote-tracking branch of that name.
    let old = json!({ "number": 12, "repo": "ada/x", "head": "published", "base": "main" });
    assert_eq!(shown_head(&mut p, old), Ok(json!("refs/remotes/origin/published")));
    // Gone from the remote (merged, then pruned): the branch the pull request was opened from.
    let pruned = json!({ "head": "deleted", "base": "main", "remote": "origin", "branch": "fix" });
    assert_eq!(shown_head(&mut p, pruned), Ok(json!("refs/heads/fix")));
    // Neither: said, never another branch shown.
    let neither = json!({ "head": "published-2", "base": "main", "remote": "origin", "branch": "gone" });
    let error = shown_head(&mut p, neither).unwrap_err();
    assert!(error.contains("origin/published-2") && error.contains("fetch origin"), "{error}");
}

#[test]
fn show_changes_refuses_what_it_cannot_resolve_in_words() {
    let lab = with_fix();
    let (inner, runs) = redirected(&lab, false, false);
    let (mut p, _, _) = rig_core(inner, runs, vec![], None);
    let none = handler(&mut p, pr_meta::SHOW, json!({})).unwrap_err();
    assert!(none.contains("pull request's pill"), "{none}");
    let data = json!({ "head": "not-fetched", "base": "main" });
    let gone = handler(&mut p, pr_meta::SHOW, json!({ "data": data })).unwrap_err();
    assert!(gone.contains("not-fetched") && gone.contains("Fetch"), "{gone}");
}
