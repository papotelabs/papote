//! End → pull request attaches the pull request's pill (`finish_pr.rs`, `pr_meta.rs`) as
//! `git.create_pull_request` does. The core is the scripted one of `github_api.rs`; the host
//! names the conversation of an End itself, so the plugin names none.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::finish_tests::{end, ended, with_identity, worktree};
use super::github_api::{Core, CoreLog, answer, opened, rig_core};
use super::push_tests::{redirected, with_github};
use super::{Rig, TempDir, call, sh};

const ACTION: &str = "pull-request";

fn core(replies: Vec<Result<Value, String>>) -> Core {
    Rc::new(RefCell::new(CoreLog { asked: Vec::new(), replies: replies.into() }))
}

/// A workspace whose `origin` is github.com with `main` fetched, a worktree for `c_1` with a commit.
fn lab_with_work() -> (TempDir, std::path::PathBuf, Core) {
    let lab = with_github();
    with_identity(&lab);
    let ws = lab.ws();
    sh(&ws, &["update-ref", "refs/remotes/origin/main", "main"]);
    sh(&ws, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
    let core = core(vec![]);
    let (inner, runs) = redirected(&lab, false, false);
    let (mut probe, _, _) = rig_core(inner, runs, Vec::new(), None);
    let folder = worktree(&mut probe, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    drop(probe);
    (lab, folder, core)
}

fn rig_with(lab: &TempDir, answers: Vec<Result<crate::host::HttpResponse, String>>, core: &Core) -> Rig {
    let (inner, runs) = redirected(lab, false, false);
    rig_core(inner, runs, answers, Some(core.clone())).0
}

#[test]
fn ending_with_a_pull_request_attaches_the_same_item_to_the_ending_conversation() {
    let (lab, folder, core) = lab_with_work();
    let local = sh(&lab.ws(), &["rev-parse", "papote/fix"]);
    let mut p = rig_with(&lab, vec![opened(12, "main", "papote/fix", true, &local)], &core);
    let done = end(&mut p, ACTION, json!({ "title": "Add b", "base": "main", "draft": true }));
    assert!(ended(&done).starts_with("Pull request #12 opened"), "{done}");
    assert!(done["warnings"].as_array().unwrap().is_empty(), "{done}");
    assert!(!folder.exists());
    let asked = core.borrow().asked.clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].0, "conversation.meta.set");
    assert_eq!(
        asked[0].1["item"],
        json!({
            "key": "pr:ada/x#12", "kind": "pull-request", "label": "#12", "state": "draft",
            "url": "https://github.com/ada/x/pull/12", "title": "Add b",
            "data": { "number": 12, "repo": "ada/x", "head": "papote/fix", "base": "main", "remote": "origin", "branch": "papote/fix" },
            "actions": [{ "id": "show-changes", "label": "Show changes", "command": "show-pr-changes" }],
        })
    );
    // The conversation is the host's to say: the end's params named `c_1`, and none goes back.
    assert!(asked[0].1.get("conversation").is_none() && asked[0].1["item"].get("plugin").is_none(), "{asked:?}");
    // One pill attached is not a sweep of them all: the next call makes the one due.
    call(&mut p, "status", json!({})).unwrap();
    assert!(core.borrow().asked[1..].iter().any(|(method, _)| method == "conversation.meta.list"));
}

#[test]
fn a_pull_request_found_open_already_is_attached_when_ending_too() {
    let (lab, _, core) = lab_with_work();
    let exists = json!({ "message": "Validation Failed", "errors": [{ "message": "A pull request already exists for ada:papote/fix." }] });
    let listed = json!([{ "number": 7, "title": "Already here", "draft": false, "html_url": "https://github.com/ada/x/pull/7", "head": { "ref": "papote/fix", "label": "ada:papote/fix" }, "base": { "ref": "main" } }]);
    let mut p = rig_with(&lab, vec![answer(422, exists), answer(200, listed)], &core);
    let done = end(&mut p, ACTION, json!({}));
    assert!(ended(&done).starts_with("A pull request into main was open already: #7"), "{done}");
    let asked = core.borrow().asked.clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let item = &asked[0].1["item"];
    assert_eq!((&item["key"], &item["state"], &item["title"]), (&json!("pr:ada/x#7"), &json!("open"), &json!("Already here")));
}

#[test]
fn a_core_that_refuses_the_pill_does_not_stop_the_end_and_the_person_is_told() {
    let (lab, folder, core) = lab_with_work();
    core.borrow_mut().replies.push_back(Err("conversation.meta.set: no conversation is calling".to_owned()));
    let local = sh(&lab.ws(), &["rev-parse", "papote/fix"]);
    let mut p = rig_with(&lab, vec![opened(3, "main", "papote/fix", false, &local)], &core);
    let done = end(&mut p, ACTION, json!({ "title": "Add b", "base": "main" }));
    assert!(ended(&done).starts_with("Pull request #3 opened"), "{done}");
    assert!(!folder.exists(), "the conversation still ends");
    let warnings = done["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{done}");
    let warning = warnings[0].as_str().unwrap();
    assert!(warning.contains("pill was not attached") && warning.contains("no conversation is calling"), "{warning}");
}
