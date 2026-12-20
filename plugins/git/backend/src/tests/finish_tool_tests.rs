//! The agent's `git.finish` (`finish_tool.rs`) through the protocol, on real temporary
//! repositories: the card it leaves and the answer it returns at once, and the refusal outside
//! the conversation's own worktree.

use std::path::Path;

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::finish_tests::{branches, lab, worktree};
use super::{Rig, plugin, sh, write};

/// The `_meta` of a tool call of `conversation` working in `folder`.
fn meta(folder: &Path, conversation: &str) -> Value {
    json!({ "papote/workingFolder": folder.display().to_string(), "papote/conversation": { "id": conversation, "title": "Fix" } })
}

/// Calls `git.finish` as `c_1` in `folder`: the whole MCP result, or Err with an error's text.
fn finish(p: &mut Rig, folder: &Path, arguments: Value) -> Result<Value, String> {
    let message =
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "finish", "arguments": arguments, "_meta": meta(folder, "c_1") } });
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();
    let result = answer["result"].clone();
    if result["isError"] == json!(true) { Err(result["content"][0]["text"].as_str().unwrap().to_owned()) } else { Ok(result) }
}

#[test]
fn it_leaves_a_card_and_returns_at_once_changing_nothing() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");

    let result = finish(&mut p, &folder, json!({})).unwrap();
    let answer: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(answer["outcome"], "asked");
    let details = answer["details"].as_str().unwrap();
    assert!(details.contains("chooses on the card") && details.contains("Stop here"), "{details}");
    assert!(folder.exists());
    assert_eq!(branches(&lab.ws()), "papote/fix");

    let card = &result["_meta"]["papote/card"];
    assert_eq!(card["kind"], "finish");
    assert!(card["fallback"].as_str().unwrap().contains("papote/fix"), "{card}");
    let data = &card["data"];
    assert_eq!((data["conversation"].as_str(), data["branch"].as_str(), data["folder"].as_str()), (Some("c_1"), Some("papote/fix"), Some(".papote/work/fix")));
    assert_eq!(data["target"], "main");
    let ids: Vec<&str> = data["actions"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["merge", "push", "discard"], "the red discard last");
    assert_eq!(data["actions"][2], json!({ "id": "discard", "title": "End and discard", "icon": "trash-2", "danger": true }));
    let details = data["details"].as_str().unwrap();
    assert!(details.contains("`papote/fix`") && details.contains("**1 commit** ahead of `main`") && details.contains("Add b"), "{details}");
    assert!(details.contains("**1 uncommitted file**") && details.contains("`c.txt`"), "{details}");
}

#[test]
fn action_puts_its_choice_first() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let result = finish(&mut p, &folder, json!({ "action": "discard" })).unwrap();
    let ids: Vec<&str> = result["_meta"]["papote/card"]["data"]["actions"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["discard", "merge", "push"]);
    assert!(finish(&mut p, &folder, json!({ "action": "keep" })).unwrap_err().contains("merge, push, pull-request or discard"));
}

#[test]
fn the_pull_request_is_offered_only_for_a_remote_on_github_over_https() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let ids = |p: &mut Rig, arguments: Value| -> Vec<String> {
        let result = finish(p, &folder, arguments).unwrap();
        result["_meta"]["papote/card"]["data"]["actions"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap().to_owned()).collect()
    };
    // No remote, then one on another host, then an ssh one: not offered.
    assert_eq!(ids(&mut p, json!({})), ["merge", "push", "discard"]);
    for url in ["https://gitlab.com/ada/x.git", "git@github.com:ada/x.git"] {
        sh(&ws, &["remote", "add", "origin", url]);
        assert_eq!(ids(&mut p, json!({})), ["merge", "push", "discard"], "{url}");
        sh(&ws, &["remote", "remove", "origin"]);
    }
    sh(&ws, &["remote", "add", "origin", "https://github.com/ada/x.git"]);
    assert_eq!(ids(&mut p, json!({})), ["merge", "push", "pull-request", "discard"], "the menu's order, the red discard last");
    let card = finish(&mut p, &folder, json!({})).unwrap();
    assert_eq!(
        card["_meta"]["papote/card"]["data"]["actions"][2],
        json!({ "id": "pull-request", "title": "End, push and open a pull request", "icon": "git-pull-request", "danger": false })
    );
    assert_eq!(ids(&mut p, json!({ "action": "pull-request" })), ["pull-request", "merge", "push", "discard"]);
    let answer: Value = serde_json::from_str(card["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(answer["details"].as_str().unwrap().contains("open a pull request"), "{answer}");
}

#[test]
fn a_discard_that_loses_nothing_reads_as_clean_up_on_the_card() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let discard = |p: &mut Rig| finish(p, &folder, json!({})).unwrap()["_meta"]["papote/card"]["data"]["actions"][2].clone();
    assert_eq!(discard(&mut p), json!({ "id": "discard", "title": "End and clean up", "icon": "brush", "danger": false }));
    commit(&folder, "b.txt", "b\n", "Add b");
    assert_eq!(discard(&mut p)["title"], "End and discard");
}

#[test]
fn the_card_leaves_the_end_to_worktree_end_which_ends_it_as_the_menu_does() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    finish(&mut p, &folder, json!({})).unwrap();
    // The person picks merge on the card: the dialog goes through endPlan and end.
    super::finish_tests::ended(&super::finish_tests::end(&mut p, "merge", json!({ "message": "Add b" })));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b");
    assert!(!folder.exists());
}

#[test]
fn it_refuses_outside_the_conversation_s_own_worktree() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let refused = |p: &mut Rig, meta: Value| {
        let error = super::call_meta(p, "finish", json!({}), meta).unwrap_err();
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
}
