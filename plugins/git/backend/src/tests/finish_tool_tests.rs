//! The agent's `git.finish` (`finish_tool.rs`) through the protocol, on real temporary
//! repositories, with a fake `confirm.ask` standing for the person: each outcome, the refusal
//! outside the conversation's own worktree, and an action that fails after the person confirmed.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::branch_tests::commit;
use super::finish_tests::{branches, lab, worktree};
use super::push_tests::{bare, github_asking, with_github};
use super::{Confirm, NativeHost, Rig, TempDir, call_meta, sh, write};
use crate::plugin::GitPlugin;

/// What the plugin asked, each `confirm.ask`'s params.
type Asked = Rc<RefCell<Vec<Value>>>;

/// A fake `confirm.ask` that keeps the params and answers `answer`.
fn person(answer: Value) -> (Confirm, Asked) {
    let asked = Asked::default();
    let kept = asked.clone();
    let confirm: Confirm = Box::new(move |params: &Value| {
        kept.borrow_mut().push(params.clone());
        Ok(answer.clone())
    });
    (confirm, asked)
}

fn rig(lab: &TempDir, confirm: Confirm) -> Rig {
    Server::new(GitPlugin::new(Box::new(NativeHost { confirm: Some(confirm), ..NativeHost::new(lab) })))
}

/// The `_meta` of a tool call of `conversation` working in `folder`.
fn meta(folder: &Path, conversation: &str) -> Value {
    json!({ "papote/workingFolder": folder.display().to_string(), "papote/conversation": { "id": conversation, "title": "Fix" } })
}

fn finish(p: &mut Rig, folder: &Path, arguments: Value) -> Result<Value, String> {
    call_meta(p, "finish", arguments, meta(folder, "c_1"))
}

fn confirmed(choice: &str, options: Value) -> Value {
    json!({ "decision": "confirmed", "choice": choice, "options": options })
}

fn field<'a>(plan: &'a Value, id: &str) -> Option<&'a Value> {
    plan["options"].as_array().unwrap().iter().find(|o| o["id"] == id)
}

#[test]
fn cancel_asks_with_three_choices_and_static_plans_and_changes_nothing() {
    let lab = lab();
    let (confirm, asked) = person(json!({ "decision": "declined", "reason": "cancelled" }));
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");

    let answer = finish(&mut p, &folder, json!({ "action": "merge" })).unwrap();
    assert_eq!(answer["outcome"], "cancelled");
    assert!(answer["details"].as_str().unwrap().contains("cancelled"), "{answer}");
    assert!(folder.exists());
    assert_eq!(branches(&lab.ws()), "papote/fix");

    let asked = asked.borrow();
    let params = &asked[0];
    let ids: Vec<&str> = params["choices"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["merge", "push", "discard"], "action puts its choice first");
    assert_eq!(params["choices"][2], json!({ "id": "discard", "title": "End and discard", "icon": "trash-2", "danger": true }));
    assert_eq!(params["choices"][0]["title"], "End and merge into the current branch");
    assert_eq!(params["target"], "papote/fix");
    let details = params["details"].as_str().unwrap();
    assert!(details.contains("`papote/fix`") && details.contains("**1 commit** ahead of `main`") && details.contains("Add b"), "{details}");
    assert!(details.contains("**1 uncommitted file**") && details.contains("`c.txt`"), "{details}");

    let plans = params["plans"].as_object().unwrap();
    assert_eq!(plans.keys().collect::<Vec<_>>(), ["discard", "merge", "push"]);
    // The merge plan holds every field any way of joining needs, each titled with when it applies.
    let merge = &plans["merge"];
    assert_eq!(field(merge, "how").unwrap()["value"], "squash");
    assert!(field(merge, "commitMessage").unwrap()["title"].as_str().unwrap().contains("rebase or merge commit"));
    assert!(field(merge, "message").unwrap()["title"].as_str().unwrap().contains("squash or merge commit"));
    assert!(field(merge, "message").unwrap()["value"].as_str().unwrap().starts_with("Fix"));
    assert_eq!(field(&plans["discard"], "understand").unwrap()["value"], false);
}

#[test]
fn a_rebase_preselected_still_drafts_the_commit_message() {
    let lab = lab();
    let (confirm, asked) = person(json!({ "decision": "declined", "reason": "stopped" }));
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    handler_settings(&mut p, json!({ "worktreeMerge": "rebase" }));
    let answer = finish(&mut p, &folder, json!({})).unwrap();
    assert!(answer["details"].as_str().unwrap().contains("stopped"), "{answer}");
    let merge = &asked.borrow()[0]["plans"]["merge"];
    assert_eq!(field(merge, "how").unwrap()["value"], "rebase");
    assert!(field(merge, "message").unwrap()["value"].as_str().unwrap().contains("Add b"), "{merge}");
    assert!(field(merge, "commitMessage").is_none(), "no uncommitted file: {merge}");
}

fn handler_settings(p: &mut Rig, values: Value) {
    let message = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": [], "settings": values } });
    p.handle(&message.to_string());
}

#[test]
fn discard_ends_the_worktree_and_says_the_conversation_ends() {
    let lab = lab();
    let (confirm, _) = person(confirmed("discard", json!({ "understand": true })));
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let answer = finish(&mut p, &folder, json!({})).unwrap();
    assert_eq!(answer["outcome"], "discarded");
    assert!(answer["details"].as_str().unwrap().contains("stop here"), "{answer}");
    assert!(!folder.exists());
    assert_eq!(branches(&lab.ws()), "");
    assert!(p.outbox().messages().iter().any(|m| m.contains("\"name\":\"branch\"")));
}

/// A fake person who confirms the merge with `options` over the card's merge plan's target, as
/// the end dialog sends it back, after running `meanwhile` (what happens while the card waits).
fn merger(options: Value, meanwhile: impl Fn() + 'static) -> Confirm {
    Box::new(move |params: &Value| {
        let mut options = options.clone();
        options["target"] = field(&params["plans"]["merge"], "target").unwrap()["value"].clone();
        meanwhile();
        Ok(confirmed("merge", options))
    })
}

#[test]
fn merge_squashes_into_the_current_branch() {
    let lab = lab();
    let ws = lab.ws();
    let confirm = merger(json!({ "how": "squash", "message": "Add b and c", "commitMessage": "unused" }), || {});
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    let answer = finish(&mut p, &folder, json!({})).unwrap();
    assert_eq!(answer["outcome"], "merged", "{answer}");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b and c");
    assert!(ws.join("b.txt").exists() && ws.join("c.txt").exists());
    assert!(!folder.exists());
}

#[test]
fn a_merge_whose_target_moved_while_the_card_waited_is_refused() {
    let lab = lab();
    let ws = lab.ws();
    let main = ws.clone();
    let confirm = merger(json!({ "how": "squash", "message": "Add b" }), move || commit(&main, "d.txt", "d\n", "Main moves on"));
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let error = finish(&mut p, &folder, json!({})).unwrap_err();
    assert!(error.starts_with("target-moved:") && error.contains("not ended"), "{error}");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Main moves on");
    assert!(folder.exists());
    // Without the plan's target, nothing merges either.
    let (confirm, _) = person(confirmed("merge", json!({ "how": "squash", "message": "Add b" })));
    let mut p = rig(&lab, confirm);
    assert!(finish(&mut p, &folder, json!({})).unwrap_err().starts_with("target-moved:"));
}

#[test]
fn the_static_merge_summary_says_what_every_way_does() {
    let lab = lab();
    let (confirm, asked) = person(json!({ "decision": "declined", "reason": "cancelled" }));
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    finish(&mut p, &folder, json!({})).unwrap();
    let merge = &asked.borrow()[0]["plans"]["merge"];
    let summary = merge["summary"].as_str().unwrap();
    for way in ["**Squash into one commit**: as one squash commit", "**Rebase onto main**: by rebasing", "**Merge commit**: with a merge commit"] {
        assert!(summary.contains(way), "{way}: {summary}");
    }
    assert!(summary.contains("go into the squash commit with a squash, and are committed first otherwise"), "{summary}");
    assert!(field(merge, "target").unwrap()["value"].as_str().unwrap().starts_with("main "));
}

#[test]
fn push_sends_the_branch_under_the_chosen_name() {
    let lab = with_github();
    super::finish_tests::with_identity(&lab);
    let (confirm, asked) = person(confirmed("push", json!({ "remote": "origin", "branch": "feature/fix" })));
    let mut p = github_asking(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let answer = finish(&mut p, &folder, json!({ "action": "push" })).unwrap();
    assert_eq!(answer["outcome"], "pushed", "{answer}");
    assert!(answer["details"].as_str().unwrap().contains("origin/feature/fix"), "{answer}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "feature/fix"]), sh(&lab.ws(), &["rev-parse", "papote/fix"]));
    assert_eq!(field(&asked.borrow()[0]["plans"]["push"], "remote").unwrap()["value"], "origin");
}

#[test]
fn a_failed_action_is_an_error_and_keeps_the_worktree() {
    let lab = lab();
    // A fresh worktree has nothing to merge: the plan blocks it, and the end refuses it.
    let (confirm, asked) = person(confirmed("merge", json!({})));
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    let error = finish(&mut p, &folder, json!({})).unwrap_err();
    assert!(error.starts_with("nothing-to-merge:") && error.contains("not ended"), "{error}");
    assert!(folder.exists());
    let blockers = &asked.borrow()[0]["plans"]["merge"]["blockers"];
    assert_eq!(blockers[0]["reason"], "nothing-to-merge");
    // A choice that is no end action, or a core that cannot ask, is an error too.
    let (confirm, _) = person(confirmed("keep", json!({})));
    let mut p = rig(&lab, confirm);
    assert!(finish(&mut p, &folder, json!({})).unwrap_err().contains("keep"));
    let mut p = super::plugin(&lab);
    assert!(finish(&mut p, &folder, json!({})).unwrap_err().contains("could not ask"));
}

#[test]
fn it_refuses_outside_the_conversation_s_own_worktree_without_asking() {
    let lab = lab();
    let (confirm, asked) = person(json!({ "decision": "declined", "reason": "cancelled" }));
    let mut p = rig(&lab, confirm);
    let folder = worktree(&mut p, &lab);
    let refused = |p: &mut Rig, meta: Value| {
        let error = call_meta(p, "finish", json!({}), meta).unwrap_err();
        assert!(error.starts_with("not-a-worktree:"), "{error}");
        error
    };
    assert!(refused(&mut p, json!({})).contains("no conversation"));
    assert!(refused(&mut p, meta(&lab.ws(), "c_1")).contains("workspace folder"));
    assert!(refused(&mut p, json!({ "papote/conversation": { "id": "c_1" } })).contains("workspace folder"));
    assert!(refused(&mut p, meta(&folder, "c_2")).contains("not this conversation's"));
    let other = lab.ws().join("src");
    std::fs::create_dir_all(&other).unwrap();
    assert!(refused(&mut p, meta(&other, "c_1")).contains("no worktree"));
    assert!(call_meta(&mut p, "finish", json!({ "action": "keep" }), meta(&folder, "c_1")).unwrap_err().contains("push, merge or discard"));
    assert!(asked.borrow().is_empty());
}

#[test]
fn the_end_has_what_preparing_left_of_the_call_less_the_reply() {
    use crate::finish_tool::end_budget;
    assert_eq!(end_budget(0), 107_000);
    // 30 s preparing: a push that needs 95 s no longer outlives the core's timer.
    assert_eq!(end_budget(30_000), 77_000);
    assert_eq!(end_budget(200_000), 0);
}
