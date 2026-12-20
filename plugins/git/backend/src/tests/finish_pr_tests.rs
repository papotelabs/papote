//! `worktree.endPlan` and `worktree.end` for **pull-request** (`finish_pr.rs`,
//! `finish_pr_plan.rs`), through the protocol on real temporary repositories. As in
//! `pull_request_tests.rs`, a bare folder stands in for `https://github.com/ada/x.git` and GitHub's
//! API is a scripted host, so no test reaches the network.

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::finish_tests::{assert_buried, blockers, end, ended, option, plan, refused, with_identity, worktree};
use super::github_api::{answer, opened, rig};
use super::push_tests::{Runs, bare, with_github};
use super::{Rig, TempDir, plugin, sh, write};

const ACTION: &str = "pull-request";

/// A workspace whose `origin` is github.com, with `main` and `develop` fetched and `main` the
/// remote's default branch.
fn fetched() -> TempDir {
    let lab = with_github();
    with_identity(&lab);
    let ws = lab.ws();
    sh(&ws, &["update-ref", "refs/remotes/origin/main", "main"]);
    sh(&ws, &["update-ref", "refs/remotes/origin/develop", "main"]);
    sh(&ws, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
    lab
}

fn ids(plan: &Value) -> Vec<&str> {
    plan["options"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap()).collect()
}

fn value<'a>(plan: &'a Value, id: &str) -> &'a Value {
    &option(plan, id).unwrap_or_else(|| panic!("no {id} in {plan}"))["value"]
}

/// How many runs were pushes, and how many asked the remote (`ls-remote`).
fn pushes(runs: &Runs) -> (usize, usize) {
    let runs = runs.borrow();
    let has = |word: &str| runs.iter().filter(|r| r.args.iter().any(|a| a == word)).count();
    (has("push"), has("ls-remote"))
}

/// GitHub's 422 when a pull request from the head is open already, then its list of open ones.
fn open_already(number: u64) -> Vec<Result<crate::host::HttpResponse, String>> {
    let exists = json!({ "message": "Validation Failed", "errors": [{ "message": "A pull request already exists for ada:papote/fix." }] });
    let url = format!("https://github.com/ada/x/pull/{number}");
    let listed = json!([{ "number": number, "html_url": url, "head": { "ref": "papote/fix", "label": "ada:papote/fix" }, "base": { "ref": "main" } }]);
    vec![answer(422, exists), answer(200, listed)]
}

#[test]
fn the_plan_drafts_the_title_the_base_and_the_description_from_the_branch() {
    let lab = fetched();
    let ws = lab.ws();
    let (mut p, seen, runs) = rig(&lab, false, Vec::new());
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    commit(&folder, "c.txt", "c\n", "Add c");
    write(&folder, "d.txt", "d\n");

    let planned = plan(&mut p, ACTION, json!({}));
    assert!(blockers(&planned).is_empty(), "{planned}");
    // One remote on GitHub: no choice to offer. The fields in the dialog's order.
    assert_eq!(ids(&planned), ["commitMessage", "branch", "title", "base", "draft", "description"]);
    assert_eq!(value(&planned, "branch"), "papote/fix");
    assert_eq!(value(&planned, "title"), "Add b", "the branch's first commit's subject");
    assert_eq!(value(&planned, "draft"), false);
    // The commit subjects as a list, oldest first, then the commit of the uncommitted files.
    assert_eq!(value(&planned, "description"), "- Add b\n- Add c\n- Fix");
    let base = option(&planned, "base").unwrap();
    assert_eq!(base["value"], "main");
    assert_eq!(base["choices"][0], json!({ "id": "main", "title": "main (default)" }));
    assert!(base["choices"].as_array().unwrap().iter().any(|c| c["id"] == "develop"), "{base}");
    let summary = planned["summary"].as_str().unwrap();
    assert!(summary.contains("github.com/ada/x") && summary.contains("into `main`") && summary.contains("`d.txt`"), "{summary}");
    // What the person typed is kept.
    let edited = plan(&mut p, ACTION, json!({ "title": "Mine", "base": "develop", "draft": true, "description": "Why" }));
    assert_eq!(
        (value(&edited, "title"), value(&edited, "base"), value(&edited, "draft"), value(&edited, "description")),
        (&json!("Mine"), &json!("develop"), &json!(true), &json!("Why"))
    );

    // A second remote on GitHub: a choice, unless the commit message takes its room (6 fields).
    sh(&ws, &["remote", "add", "fork", "https://github.com/bob/x.git"]);
    let crowded = plan(&mut p, ACTION, json!({}));
    assert!(option(&crowded, "remote").is_none() && ids(&crowded).len() == 6, "{crowded}");
    assert!(crowded["warnings"][0].as_str().unwrap().starts_with("Pushes to origin"), "{crowded}");
    sh(&folder, &["add", "-A"]);
    sh(&folder, &["commit", "-q", "-m", "Add d"]);
    let roomy = plan(&mut p, ACTION, json!({}));
    assert_eq!(ids(&roomy), ["remote", "branch", "title", "base", "draft", "description"]);
    assert_eq!(option(&roomy, "remote").unwrap()["choices"], json!([{ "id": "fork", "title": "fork" }, { "id": "origin", "title": "origin" }]));
    assert_eq!(value(&roomy, "remote"), "origin");
    // A remote not on GitHub is not among them.
    sh(&ws, &["remote", "add", "lab", "https://gitlab.com/ada/x.git"]);
    assert!(!option(&plan(&mut p, ACTION, json!({})), "remote").unwrap()["choices"].to_string().contains("lab"));
    // A plan changes nothing and asks nobody.
    assert!(seen.borrow().is_empty() && runs.borrow().is_empty());
}

#[test]
fn it_is_blocked_without_a_remote_on_github_over_https_and_with_nothing_to_merge() {
    let lab = super::finish_tests::lab();
    let ws = lab.ws();
    let mut p: Rig = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    assert_eq!(blockers(&plan(&mut p, ACTION, json!({}))), ["not-github"]);
    for url in ["https://gitlab.com/ada/x.git", "git@github.com:ada/x.git"] {
        sh(&ws, &["remote", "add", "origin", url]);
        assert_eq!(blockers(&plan(&mut p, ACTION, json!({}))), ["not-github"], "{url}");
        let message = refused(&end(&mut p, ACTION, json!({})), "not-github");
        assert!(message.contains("github.com") && message.contains("End and push to a branch"), "{message}");
        sh(&ws, &["remote", "remove", "origin"]);
    }
    assert!(folder.exists());

    // On GitHub, a branch with nothing the base lacks has nothing to open.
    let lab = fetched();
    let (mut p, _, _) = rig(&lab, false, Vec::new());
    worktree(&mut p, &lab);
    let planned = plan(&mut p, ACTION, json!({}));
    assert_eq!(blockers(&planned), ["no-changes"], "{planned}");
    assert_eq!(blockers(&plan(&mut p, ACTION, json!({ "title": " " })))[..1], ["empty-title"]);
    assert_eq!(blockers(&plan(&mut p, ACTION, json!({ "base": "papote/fix" })))[..1], ["same-branch"]);
}

#[test]
fn it_pushes_opens_the_pull_request_and_ends_with_its_number_and_page() {
    let lab = fetched();
    let ws = lab.ws();
    // The worktree's branch is made from main, so its commit is known before it is made.
    let (mut probe, _, _) = rig(&lab, false, Vec::new());
    let folder = worktree(&mut probe, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    commit(&folder, "c.txt", "c\n", "Add c");
    let local = sh(&ws, &["rev-parse", "papote/fix"]);
    drop(probe);
    let (mut p, seen, runs) = rig(&lab, false, vec![opened(12, "main", "papote/fix", true, &local)]);
    let options = json!({ "title": "Add b and c", "base": "main", "draft": true, "description": "- Add b\n- Add c" });
    let done = end(&mut p, ACTION, options);
    let message = ended(&done);
    assert!(message.starts_with("Pull request #12 opened: https://github.com/ada/x/pull/12"), "{message}");
    assert!(message.contains("papote/fix was pushed to origin as papote/fix") && message.contains("local branch papote/fix stays"), "{message}");
    assert_eq!(done["link"], json!({ "title": "Pull request #12", "url": "https://github.com/ada/x/pull/12" }));
    assert!(done["warnings"].as_array().unwrap().is_empty(), "GitHub's head is the local commit: {done}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "papote/fix"]), local);
    assert_eq!(sh(&ws, &["config", "branch.papote/fix.merge"]), "refs/heads/papote/fix");
    // One push, with -u, never forced; the remote was asked once, after it, and found it there.
    assert_eq!(pushes(&runs), (1, 1), "{:?}", runs.borrow());
    let push = runs.borrow().iter().find(|r| r.args.iter().any(|a| a == "push")).unwrap().clone();
    assert!(push.args.contains(&"-u".to_owned()) && push.args.iter().all(|a| !a.starts_with('+') && a != "--force"), "{push:?}");
    let seen = seen.borrow();
    assert_eq!(seen.len(), 1, "the base was given: GitHub is asked only to open it");
    assert_eq!(seen[0].url, "https://api.github.com/repos/ada/x/pulls");
    assert_eq!(
        seen[0].json,
        Some(json!({ "title": "Add b and c", "head": "papote/fix", "base": "main", "draft": true, "body": "- Add b\n- Add c\n\nPapote-Conversation: c_1" }))
    );
    assert!(!folder.exists());
    assert_buried(&lab, "fix", "pull-request");
    let again = ended(&end(&mut p, ACTION, json!({})));
    assert!(again.contains("ended already (pull-request)"), "{again}");
}

#[test]
fn a_refusal_after_the_push_keeps_the_conversation_and_a_retry_does_not_push_again() {
    let lab = fetched();
    let ws = lab.ws();
    let forbidden = answer(403, json!({ "message": "Resource not accessible by personal access token" }));
    let (mut p, seen, runs) = rig(&lab, false, vec![forbidden, opened(5, "main", "papote/fix", false, &"0".repeat(40))]);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");

    let message = refused(&end(&mut p, ACTION, json!({ "commitMessage": "Add c" })), "credentials");
    assert!(message.starts_with("papote/fix was pushed to origin as papote/fix, but the pull request could not be opened"), "{message}");
    assert!(message.contains("pull requests: write") && message.contains("worktree stay") && message.contains("committed first"), "{message}");
    assert!(folder.exists(), "the conversation stays");
    let local = sh(&ws, &["rev-parse", "papote/fix"]);
    assert_eq!(sh(&bare(&lab), &["rev-parse", "papote/fix"]), local);
    assert_eq!(pushes(&runs), (1, 1));

    // Pushed: the remote and the name are fixed, the dialog no longer offers them.
    let planned = plan(&mut p, ACTION, json!({}));
    assert_eq!(ids(&planned), ["title", "base", "draft", "description"], "{planned}");
    assert!(planned["summary"].as_str().unwrap().contains("as `papote/fix` already"), "{planned}");
    let message = ended(&end(&mut p, ACTION, json!({ "title": "Add b" })));
    assert!(message.starts_with("Pull request #5 opened"), "{message}");
    assert_eq!(pushes(&runs), (1, 2), "the retry asked the remote and did not push again: {:?}", runs.borrow());
    assert_eq!(seen.borrow().len(), 2);
    assert!(!folder.exists());
}

#[test]
fn a_pull_request_open_already_ends_with_its_number_and_page() {
    let lab = fetched();
    let (mut p, _, runs) = rig(&lab, false, open_already(7));
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let done = end(&mut p, ACTION, json!({}));
    let message = ended(&done);
    assert!(message.starts_with("A pull request into main was open already: #7: https://github.com/ada/x/pull/7"), "{message}");
    assert_eq!(done["link"], json!({ "title": "Pull request #7", "url": "https://github.com/ada/x/pull/7" }));
    assert!(done["warnings"].as_array().unwrap().is_empty(), "{done}");
    assert_eq!(pushes(&runs).0, 1);
    assert!(!folder.exists());
    assert_buried(&lab, "fix", "pull-request");
}
