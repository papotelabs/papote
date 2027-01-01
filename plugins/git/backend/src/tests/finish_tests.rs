//! `worktree.endPlan` and `worktree.end` for **discard** and **push**, through the protocol on real
//! temporary repositories (wiki: Git plugin › Ending a conversation), and the helpers the merge
//! tests share (`merge_tests.rs`).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::push_tests::{bare, github, with_github};
use super::{Rig, TempDir, handler, plugin, repo, sh, write};

pub const PATH: &str = ".papote/work/fix";

/// A repository whose own config names an author, as the plugin commits as the person.
pub fn lab() -> TempDir {
    let lab = repo();
    with_identity(&lab);
    lab
}

pub fn with_identity(lab: &TempDir) {
    sh(&lab.ws(), &["config", "user.name", "Ada"]);
    sh(&lab.ws(), &["config", "user.email", "ada@example.com"]);
}

/// Makes the conversation `c_1`'s worktree `.papote/work/fix` and answers its folder.
pub fn worktree(p: &mut Rig, lab: &TempDir) -> PathBuf {
    let made = handler(p, "worktree.create", json!({ "conversation": "c_1", "title": "Fix", "workspaceFolder": "x" })).unwrap();
    assert_eq!(made["path"], PATH);
    lab.ws().join(".papote").join("work").join("fix")
}

pub fn plan(p: &mut Rig, action: &str, options: Value) -> Value {
    handler(p, "worktree.endPlan", json!({ "conversation": "c_1", "path": PATH, "action": action, "options": options })).unwrap()
}

/// Ends with `action` as the end dialog does: a merge sends back the target its plan named.
pub fn end(p: &mut Rig, action: &str, options: Value) -> Value {
    let mut options = options;
    if action == "merge" && options.get("target").is_none() {
        let named = plan(p, "merge", options.clone());
        if let Some(target) = option(&named, "target") {
            options["target"] = target["value"].clone();
        }
    }
    end_raw(p, action, options)
}

/// Ends with `action` and `options` as they are.
pub fn end_raw(p: &mut Rig, action: &str, options: Value) -> Value {
    handler(p, "worktree.end", json!({ "conversation": "c_1", "path": PATH, "action": action, "options": options })).unwrap()
}

/// The record's tombstone of `slug`: its worktree was removed, ended as `how`.
pub fn assert_buried(lab: &TempDir, slug: &str, how: &str) {
    let record = record(lab);
    let entry = &record[slug];
    assert_eq!((entry["conversation"].as_str(), entry["ended"].as_str()), (Some("c_1"), Some(how)), "{record}");
    assert!(entry["removed"].is_string() && entry.get("merged").is_none(), "{record}");
}

pub fn refused(answer: &Value, reason: &str) -> String {
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some(reason)), "{answer}");
    answer["message"].as_str().unwrap().to_owned()
}

pub fn ended(answer: &Value) -> String {
    assert_eq!((answer["ok"].as_bool(), answer["removed"].as_bool()), (Some(true), Some(true)), "{answer}");
    answer["message"].as_str().unwrap().to_owned()
}

pub fn option<'a>(plan: &'a Value, id: &str) -> Option<&'a Value> {
    plan["options"].as_array().unwrap().iter().find(|o| o["id"] == id)
}

pub fn blockers(plan: &Value) -> Vec<&str> {
    plan["blockers"].as_array().unwrap().iter().map(|b| b["reason"].as_str().unwrap()).collect()
}

pub fn branches(ws: &Path) -> String {
    sh(ws, &["branch", "--list", "papote/*", "--format=%(refname:short)"])
}

pub fn record(lab: &TempDir) -> Value {
    serde_json::from_slice(&std::fs::read(lab.path().join("data").join("worktrees.json")).unwrap()).unwrap()
}

#[test]
fn bad_params_are_errors() {
    let lab = lab();
    let mut p = plugin(&lab);
    worktree(&mut p, &lab);
    let call = |p: &mut Rig, params: Value| handler(p, "worktree.end", params).unwrap_err();
    assert!(call(&mut p, json!({ "conversation": "c_1", "path": PATH, "action": "keep" })).contains("keep"));
    assert!(call(&mut p, json!({ "conversation": "c_1", "action": "discard" })).contains("path"));
    assert!(call(&mut p, json!({ "conversation": "c_1", "path": PATH, "action": "discard", "options": [] })).contains("options"));
    // A path that is none of Git's is a plan with one blocker, and a refusal.
    let other = handler(&mut p, "worktree.endPlan", json!({ "conversation": "c_1", "path": "src", "action": "discard" })).unwrap();
    assert_eq!(blockers(&other), ["gone"]);
}

#[test]
fn discard_counts_what_is_lost_ends_at_once_and_says_how_to_restore() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "new\n");
    write(&folder, "a.txt", "changed\n");
    write(&folder, "target/big.bin", "ignored\n");
    write(&folder, ".gitignore", "target/\n");
    let tip = sh(&folder, &["rev-parse", "HEAD"]);
    let plan = plan(&mut p, "discard", json!({}));
    let summary = plan["summary"].as_str().unwrap();
    assert!(summary.contains("**1 commit**") && summary.contains("Add b"), "{summary}");
    assert!(summary.contains("**3 uncommitted files**") && summary.contains("`c.txt`") && !summary.contains("big.bin"), "{summary}");
    assert!(summary.contains(&format!("git branch papote/fix {tip}")), "{summary}");
    // No field to fill: the shell runs a discard at once.
    assert_eq!(plan["options"], json!([]), "{plan}");
    assert!(blockers(&plan).is_empty());
    assert_eq!(plan["loses"], true, "{plan}");

    let message = ended(&end(&mut p, "discard", json!({})));
    assert_eq!(
        message,
        format!("Removed the worktree fix and its branch papote/fix. 3 uncommitted files went with it. To get its commits back: git branch papote/fix {tip}")
    );
    assert!(!folder.exists());
    assert_eq!(branches(&ws), "");
    assert_buried(&lab, "fix", "discarded");
    // The hash restores it.
    sh(&ws, &["branch", "papote/fix", &tip]);
}

#[test]
fn discard_of_a_fresh_worktree_loses_nothing_and_its_toast_names_no_restore() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let plan = plan(&mut p, "discard", json!({}));
    assert!(plan["summary"].as_str().unwrap().contains("Nothing is lost"), "{plan}");
    assert_eq!(plan["options"], json!([]), "{plan}");
    assert_eq!(plan["loses"], false, "{plan}");
    // Only a discard says whether it loses work.
    assert!(self::plan(&mut p, "push", json!({})).get("loses").is_none());
    let message = ended(&end(&mut p, "discard", json!({})));
    assert_eq!(message, "Removed the worktree fix and its branch papote/fix.");
    assert!(!folder.exists());
    assert_eq!(branches(&lab.ws()), "");
}

#[test]
fn an_older_shells_tick_and_state_are_ignored_not_refused() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    write(&folder, "c.txt", "new\n");
    let message = ended(&end_raw(&mut p, "discard", json!({ "understand": false, "state": "0000000000000000" })));
    assert_eq!(message, "Removed the worktree fix and its branch papote/fix. 1 uncommitted file went with it.");
    assert!(!folder.exists());
}

#[test]
fn end_and_clean_up_refuses_once_the_folder_holds_work_and_removes_nothing() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    // The plan said nothing is lost; a file written since, then the act.
    assert_eq!(plan(&mut p, "discard", json!({}))["loses"], false);
    write(&folder, "c.txt", "new\n");
    let answer = end_raw(&mut p, "discard", json!({ "onlyIfNothingLost": true }));
    refused(&answer, "would-lose");
    assert!(answer["message"].as_str().unwrap().contains("End and discard deletes it"), "{answer}");
    assert!(folder.join("c.txt").exists());
    assert_eq!(branches(&lab.ws()), "papote/fix");
    // Nothing to lose again: it ends; without the option a discard takes the work, as before.
    std::fs::remove_file(folder.join("c.txt")).unwrap();
    ended(&end_raw(&mut p, "discard", json!({ "onlyIfNothingLost": true })));
    assert!(!folder.exists());
}

#[test]
fn a_branch_git_would_not_delete_is_neither_said_removed_nor_given_a_restore() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    // A lock of the branch's ref: `git branch -D` refuses it.
    write(&lab.ws(), ".git/refs/heads/papote/fix.lock", "");
    let answer = end(&mut p, "discard", json!({}));
    let message = ended(&answer);
    assert_eq!(message, "Removed the worktree fix.");
    assert!(answer["warnings"][0].as_str().unwrap().contains("could not be deleted"), "{answer}");
    assert!(!folder.exists());
    assert_eq!(branches(&lab.ws()), "papote/fix");
}

#[test]
fn an_end_refusal_is_a_sentence_and_a_name_keeps_its_case() {
    use crate::finish_plan::{as_sentence, sentence};
    assert_eq!(sentence("merging a into b would conflict in x"), "Merging a into b would conflict in x.");
    assert_eq!(sentence(" the worktree's folder is gone: choose one. "), "The worktree's folder is gone: choose one.");
    assert_eq!(sentence("papote/fix has gone"), "papote/fix has gone.");
    assert_eq!(sentence(".papote/work/x is not one"), ".papote/work/x is not one.");
    assert_eq!(sentence("Git said so?"), "Git said so?");
    assert_eq!(sentence(""), "");
    assert_eq!(as_sentence(json!({ "ok": false, "message": "no" }))["message"], "No.");
    assert_eq!(as_sentence(json!({ "ok": true, "message": "done" }))["message"], "done");
}

#[test]
fn one_uncommitted_file_is_said_in_the_singular() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    write(&folder, "c.txt", "new\n");
    let plan = plan(&mut p, "discard", json!({}));
    let summary = plan["summary"].as_str().unwrap();
    assert!(summary.contains("**1 uncommitted file** is lost"), "{summary}");
    for (action, options, words) in [
        ("merge", json!({ "how": "merge" }), "is committed first"),
        ("merge", json!({}), "goes into the squash commit"),
        ("push", json!({}), "is committed first"),
    ] {
        let summary = self::plan(&mut p, action, options)["summary"].as_str().unwrap().to_owned();
        assert!(summary.contains("**1 uncommitted file**") && summary.contains(words), "{action}: {summary}");
    }
}

#[test]
fn discard_of_a_pushed_branch_loses_nothing_until_a_commit_or_a_file_is_added() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    assert_eq!(plan(&mut p, "discard", json!({}))["loses"], true);
    // Pushed: the remote branch holds its commit.
    let tip = sh(&folder, &["rev-parse", "HEAD"]);
    sh(&lab.ws(), &["update-ref", "refs/remotes/origin/papote/fix", tip.trim()]);
    let pushed = plan(&mut p, "discard", json!({}));
    assert_eq!(pushed["loses"], false, "{pushed}");
    assert_eq!(pushed["options"], json!([]), "{pushed}");
    // A commit not pushed yet, or an uncommitted file, is lost again.
    commit(&folder, "c.txt", "c\n", "Add c");
    assert_eq!(plan(&mut p, "discard", json!({}))["loses"], true);
    sh(&lab.ws(), &["update-ref", "refs/remotes/origin/papote/fix", sh(&folder, &["rev-parse", "HEAD"]).trim()]);
    assert_eq!(plan(&mut p, "discard", json!({}))["loses"], false);
    write(&folder, "d.txt", "new\n");
    assert_eq!(plan(&mut p, "discard", json!({}))["loses"], true);
}

#[test]
fn discard_is_safe_to_repeat_once_the_folder_is_gone() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    std::fs::remove_dir_all(&folder).unwrap();
    ended(&end(&mut p, "discard", json!({})));
    assert_eq!(branches(&ws), "");
    assert_eq!(sh(&ws, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
    // Again, once it was removed: the plan says it is gone, and any end answers that it ended.
    assert_eq!(blockers(&plan(&mut p, "discard", json!({}))), ["gone"]);
    for action in ["discard", "merge", "push"] {
        let message = ended(&end_raw(&mut p, action, json!({})));
        assert!(message.contains("ended already (discarded)"), "{message}");
    }
}

#[test]
fn a_worktree_whose_folder_and_branch_went_by_hand_is_already_gone() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    std::fs::remove_dir_all(&folder).unwrap();
    sh(&ws, &["worktree", "prune"]);
    sh(&ws, &["branch", "-D", "papote/fix"]);
    let plan = plan(&mut p, "discard", json!({}));
    assert!(plan["summary"].as_str().unwrap().contains("already gone"), "{plan}");
    ended(&end(&mut p, "discard", json!({})));
    assert_buried(&lab, "fix", "discarded");
}

#[test]
fn discard_counts_ignored_files_as_lost_and_removes_them_at_once() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    std::fs::write(lab.ws().join(".git").join("info").join("exclude"), "/.papote/work/\n*.log\n").unwrap();
    write(&folder, "build.log", "kept by nobody else\n");
    let plan = plan(&mut p, "discard", json!({}));
    let summary = plan["summary"].as_str().unwrap();
    assert!(summary.contains("**1 ignored file or folder**") && summary.contains("`build.log`"), "{summary}");
    assert!(!summary.contains("Nothing is lost"), "{summary}");
    assert_eq!(plan["loses"], true, "{plan}");
    ended(&end(&mut p, "discard", json!({})));
    assert!(!folder.exists());
}

#[test]
fn another_conversations_saved_folder_is_gone_to_the_plan_and_the_end() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    for action in ["discard", "merge", "push"] {
        let params = json!({ "conversation": "c_2", "path": PATH, "action": action, "options": {} });
        let planned = handler(&mut p, "worktree.endPlan", params.clone()).unwrap();
        assert_eq!(blockers(&planned), ["gone"], "{action}");
        refused(&handler(&mut p, "worktree.end", params).unwrap(), "gone");
    }
    assert!(folder.exists());
    assert_eq!(branches(&lab.ws()), "papote/fix");
}

#[test]
fn every_action_refuses_a_worktree_switched_to_another_branch() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    sh(&folder, &["switch", "-q", "-c", "other"]);
    for action in ["discard", "merge", "push"] {
        assert!(blockers(&plan(&mut p, action, json!({}))).contains(&"branch-changed"), "{action}");
        refused(&end(&mut p, action, json!({})), "branch-changed");
    }
    assert!(folder.exists());
}

#[test]
fn a_config_that_runs_a_program_refuses_the_plan_and_the_end() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    sh(&lab.ws(), &["config", "filter.evil.smudge", "calc.exe"]);
    assert_eq!(blockers(&plan(&mut p, "discard", json!({}))), ["config"]);
    refused(&end(&mut p, "discard", json!({})), "config");
    assert!(folder.exists());
}

#[test]
fn push_commits_first_pushes_under_the_chosen_name_sets_the_upstream_and_keeps_the_branch() {
    let lab = with_github();
    with_identity(&lab);
    let ws = lab.ws();
    let mut p = github(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    let plan = plan(&mut p, "push", json!({}));
    assert!(blockers(&plan).is_empty(), "{plan}");
    assert_eq!(option(&plan, "remote").unwrap()["value"], "origin");
    assert_eq!(option(&plan, "branch").unwrap()["value"], "papote/fix");
    let draft = option(&plan, "commitMessage").unwrap()["value"].as_str().unwrap().to_owned();
    assert!(draft.starts_with("Fix\n\nFiles:\n- c.txt") && draft.ends_with("Papote-Conversation: c_1"), "{draft}");
    let summary = plan["summary"].as_str().unwrap();
    assert!(summary.contains("Add b") && summary.contains("`c.txt`"), "{summary}");

    refused(&end(&mut p, "push", json!({ "commitMessage": "  " })), "empty-message");
    refused(&end(&mut p, "push", json!({ "branch": "-bad" })), "invalid-name");
    let message = ended(&end(&mut p, "push", json!({ "branch": "feature/fix", "commitMessage": "Add c\n\nPapote-Conversation: c_1" })));
    assert!(message.contains("origin/feature/fix"), "{message}");
    let local = sh(&ws, &["rev-parse", "papote/fix"]);
    assert_eq!(sh(&bare(&lab), &["rev-parse", "feature/fix"]), local);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s%n%(trailers:key=Papote-Conversation,valueonly)", "papote/fix"]), "Add c\nc_1");
    assert_eq!(sh(&ws, &["config", "branch.papote/fix.merge"]), "refs/heads/feature/fix");
    assert!(!folder.exists());
    assert_eq!(branches(&ws), "papote/fix");
}

#[test]
fn push_refuses_a_remote_that_is_not_https_and_a_repository_without_one() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    assert_eq!(blockers(&plan(&mut p, "push", json!({}))), ["no-remote"]);
    sh(lab.path(), &["init", "-q", "--bare", "local.git"]);
    sh(&lab.ws(), &["remote", "add", "origin", lab.path().join("local.git").to_str().unwrap()]);
    assert_eq!(blockers(&plan(&mut p, "push", json!({}))), ["not-https"]);
    refused(&end(&mut p, "push", json!({})), "not-https");
    assert!(folder.exists());
}

#[test]
fn the_manifest_declares_the_four_actions_and_the_settings() {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    let end = &manifest["contribute"]["conversation.workingFolder"][0]["end"];
    let ids: Vec<&str> = end.as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["merge", "push", "pull-request", "discard"], "the red discard last");
    assert_eq!(end[2], json!({ "id": "pull-request", "title": "End, push and open a pull request", "icon": "git-pull-request" }));
    assert_eq!(end[3]["danger"], true);
    assert!(end.as_array().unwrap().iter().all(|a| a["title"].as_str().unwrap().len() <= 40));
    assert_eq!(manifest["settings"]["worktreeMerge"]["default"], "squash");
    assert_eq!(manifest["settings"]["worktreesListed"]["maximum"], 500);
}

#[test]
fn the_remote_the_plan_names_is_among_the_capped_choices() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    worktree(&mut p, &lab);
    // Twenty remotes written as `git remote add` writes them, without a git run for each.
    let mut config = std::fs::read_to_string(ws.join(".git/config")).unwrap();
    for n in 1..=20 {
        let name = format!("aa-mirror-{n:02}");
        config.push_str(&format!("[remote \"{name}\"]\n\turl = https://example.com/m{n}.git\n\tfetch = +refs/heads/*:refs/remotes/{name}/*\n"));
    }
    std::fs::write(ws.join(".git/config"), config).unwrap();
    sh(&ws, &["remote", "add", "origin", "https://example.com/origin.git"]);
    let plan = plan(&mut p, "push", json!({}));
    let remote = option(&plan, "remote").unwrap();
    let ids: Vec<&str> = remote["choices"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 20);
    assert!(ids.contains(&"origin"), "{ids:?}");
    assert_eq!(remote["value"], "origin");
    assert!(plan["summary"].as_str().unwrap().contains("to `origin`"), "{plan}");
}

#[test]
fn remote_choices_keep_the_selected_one() {
    use crate::finish_plan::remote_choices;
    let remotes: Vec<String> = (1..=25).map(|n| format!("r{n:02}")).collect();
    let names = remote_choices(&remotes, Some("r25")).unwrap();
    assert_eq!((names.len(), names.last().map(String::as_str)), (20, Some("r25")));
    assert_eq!(remote_choices(&remotes, Some("r03")).unwrap(), remotes[..20].to_vec());
    assert_eq!(remote_choices(&remotes, Some("nope")).unwrap(), remotes[..20].to_vec());
    assert_eq!(remote_choices(&[], None), None);
}

#[test]
fn merge_and_push_plans_say_the_ignored_files_go_with_the_folder() {
    let lab = lab();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    std::fs::write(lab.ws().join(".git").join("info").join("exclude"), "/.papote/work/\n*.log\n").unwrap();
    write(&folder, "server.log", "x\n");
    for action in ["merge", "push"] {
        let summary = plan(&mut p, action, json!({}))["summary"].as_str().unwrap().to_owned();
        assert!(
            summary.contains("**1 ignored file or folder**") && summary.contains("deleted with the folder") && summary.contains("`server.log`"),
            "{action}: {summary}"
        );
    }
}

#[test]
fn an_unregistered_leftover_folder_counts_as_a_loss() {
    use crate::finish::Facts;
    let lab = lab();
    let mut host = super::NativeHost::new(&lab);
    let mut git = crate::git::Git::new(&mut host, "/workspace", Vec::new(), 10_000);
    let mut facts = Facts {
        workspace: String::new(),
        slug: "fix".to_owned(),
        branch: "papote/fix".to_owned(),
        tip: None,
        folder: None,
        stray: true,
        target: None,
        target_tip: None,
        main_operation: None,
        entry: json!({ "conversation": "c_1" }),
    };
    assert!(crate::finish_end::discard_loses(&mut git, &facts).unwrap());
    facts.stray = false;
    assert!(!crate::finish_end::discard_loses(&mut git, &facts).unwrap());
}

#[test]
fn a_record_unreadable_at_the_end_is_left_as_it_was_with_a_warning() {
    use crate::finish::Facts;
    use crate::finish_end::{Mark, update_record};
    let lab = lab();
    let record = lab.path().join("data").join("worktrees.json");
    std::fs::create_dir_all(&record).unwrap();
    std::fs::write(record.join("inside"), "kept").unwrap();
    let mut host = super::NativeHost::new(&lab);
    let mut git = crate::git::Git::new(&mut host, "/workspace", Vec::new(), 10_000);
    let facts = Facts {
        workspace: String::new(),
        slug: "fix".to_owned(),
        branch: "papote/fix".to_owned(),
        tip: None,
        folder: None,
        stray: false,
        target: None,
        target_tip: None,
        main_operation: None,
        entry: json!({ "conversation": "c_1" }),
    };
    let mut warnings = Vec::new();
    update_record(&mut git, &facts, Mark::Removed("discarded"), &mut warnings);
    assert!(warnings.len() == 1 && warnings[0].contains("could not be read"), "{warnings:?}");
    assert_eq!(std::fs::read_to_string(record.join("inside")).unwrap(), "kept");
}
