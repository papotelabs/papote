//! `stage`, `unstage` and `commit`, as handlers and as the agent's tools, on real temporary
//! repositories: the refusals, the notices and the settings (`push` is in `push_tests.rs`).

use std::path::Path;

use serde_json::{Value, json};

use super::branch_tests::{commit, sh_any};
use super::{Rig, TempDir, call, call_meta, handler, plugin, repo, sh, write};

fn refused<'a>(answer: &'a Value, reason: &str) -> &'a str {
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some(reason)), "{answer}");
    answer["message"].as_str().unwrap()
}

fn ok(answer: &Value) {
    assert_eq!(answer["ok"], true, "{answer}");
}

/// The files of the index that differ from HEAD, as `M a.txt` lines.
fn staged(ws: &Path) -> Vec<String> {
    sh(ws, &["diff", "--cached", "--name-status"]).lines().map(|l| l.replace('\t', " ")).collect()
}

fn untracked(ws: &Path) -> Vec<String> {
    sh(ws, &["ls-files", "--others", "--exclude-standard"]).lines().map(str::to_owned).collect()
}

fn settings(p: &mut Rig, values: &Value) {
    let message = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": [], "settings": values } });
    p.handle(&message.to_string());
}

fn changes_notices(p: &mut Rig) -> usize {
    p.outbox().messages().iter().filter(|m| m.contains("\"name\":\"changes\"")).count()
}

#[test]
fn stage_takes_the_paths_given_literally_and_all() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "a.txt", "changed\n");
    write(&ws, "b.txt", "bee\n");
    write(&ws, "x.txt", "ex\n");
    write(&ws, "[x].txt", "brackets\n");
    write(&ws, "-n.txt", "dash\n");
    let mut p = plugin(&lab);

    ok(&handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap());
    assert_eq!(staged(&ws), ["A b.txt"]);
    // A pattern is a name, not a pattern; a leading dash is not an option.
    let answer = handler(&mut p, "stage", json!({ "paths": ["[x].txt", "-n.txt"] })).unwrap();
    ok(&answer);
    assert_eq!(answer["count"], 2);
    assert_eq!(staged(&ws), ["A -n.txt", "A [x].txt", "A b.txt"]);
    assert_eq!(untracked(&ws), ["x.txt"]);

    let answer = handler(&mut p, "stage", json!({ "all": true })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["all"].as_bool()), (Some(true), Some(true)));
    assert!(untracked(&ws).is_empty());
    assert!(staged(&ws).contains(&"M a.txt".to_owned()));
}

#[test]
fn stage_takes_a_deletion_and_refuses_a_path_that_is_not_there() {
    let lab = repo();
    let ws = lab.ws();
    std::fs::remove_file(ws.join("a.txt")).unwrap();
    let mut p = plugin(&lab);
    ok(&handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap());
    assert_eq!(staged(&ws), ["D a.txt"]);
    let answer = handler(&mut p, "stage", json!({ "paths": ["nope.txt"] })).unwrap();
    refused(&answer, "not-found");
}

#[test]
fn stage_and_unstage_need_paths_or_all_and_nothing_else() {
    let lab = repo();
    let mut p = plugin(&lab);
    for method in ["stage", "unstage"] {
        assert!(handler(&mut p, method, json!({})).unwrap_err().contains("paths"));
        assert!(handler(&mut p, method, json!({ "paths": [], "all": false })).is_err());
        assert!(handler(&mut p, method, json!({ "paths": ["a.txt"], "all": true })).unwrap_err().contains("not both"));
        assert!(handler(&mut p, method, json!({ "paths": ["../x"] })).unwrap_err().contains("leaves the repository"));
        assert!(handler(&mut p, method, json!({ "paths": [1] })).is_err());
        assert!(handler(&mut p, method, json!({ "paths": "a.txt" })).is_err());
        assert!(handler(&mut p, method, json!({ "paths": ["a.txt"], "force": true })).unwrap_err().contains("unknown argument"));
    }
}

#[test]
fn unstage_puts_files_back_and_keeps_their_content() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "a.txt", "changed\n");
    write(&ws, "b.txt", "bee\n");
    let mut p = plugin(&lab);
    handler(&mut p, "stage", json!({ "all": true })).unwrap();
    ok(&handler(&mut p, "unstage", json!({ "paths": ["a.txt"] })).unwrap());
    assert_eq!(staged(&ws), ["A b.txt"]);
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "changed\n");
    let answer = handler(&mut p, "unstage", json!({ "all": true })).unwrap();
    assert_eq!(answer["all"], true);
    ok(&answer);
    assert!(staged(&ws).is_empty());
    assert_eq!(untracked(&ws), ["b.txt"]);
    assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "bee\n");
}

#[test]
fn unstage_before_the_first_commit_removes_from_the_index_only() {
    let lab = TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q"]);
    write(&ws, "one.txt", "1\n");
    write(&ws, "two.txt", "2\n");
    write(&ws, "dir/three.txt", "3\n");
    let mut p = plugin(&lab);
    ok(&handler(&mut p, "stage", json!({ "all": true })).unwrap());
    assert_eq!(sh(&ws, &["ls-files"]), "dir/three.txt\none.txt\ntwo.txt");
    ok(&handler(&mut p, "unstage", json!({ "paths": ["one.txt", "dir"] })).unwrap());
    assert_eq!(sh(&ws, &["ls-files"]), "two.txt");
    ok(&handler(&mut p, "unstage", json!({ "all": true })).unwrap());
    assert_eq!(sh(&ws, &["ls-files"]), "");
    assert_eq!(std::fs::read_to_string(ws.join("one.txt")).unwrap(), "1\n");
    assert_eq!(std::fs::read_to_string(ws.join("dir/three.txt")).unwrap(), "3\n");
}

#[test]
fn a_write_that_worked_tells_the_views_and_a_refusal_does_not() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    let mut p = plugin(&lab);
    handler(&mut p, "stage", json!({ "paths": ["nope.txt"] })).unwrap();
    assert_eq!(changes_notices(&mut p), 0);
    handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(changes_notices(&mut p), 1);
    let first = p.outbox().messages().iter().rev().find(|m| m.contains("\"name\":\"changes\"")).unwrap().clone();
    assert!(first.contains("\"fingerprint\":\""), "{first}");
    // The same state told again is still told: a write always refreshes the pane.
    handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(changes_notices(&mut p), 2);
    // `changes` after it finds the fingerprint already known.
    handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(changes_notices(&mut p), 2);
}

#[test]
fn commit_makes_a_commit_with_the_settings_identity() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    sh(&ws, &["add", "b.txt"]);
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    let answer = handler(&mut p, "commit", json!({ "message": "Add bee\n\n# not a comment\nbody" })).unwrap();
    ok(&answer);
    assert_eq!((answer["branch"].as_str(), answer["summary"].as_str(), answer["amended"].as_bool()), (Some("main"), Some("Add bee"), Some(false)));
    assert_eq!(answer["commit"].as_str().unwrap(), sh(&ws, &["rev-parse", "--short=7", "HEAD"]));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%an <%ae> | %cn"]), "Grace <grace@example.com> | Grace");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%B"]), "Add bee\n\n# not a comment\nbody");
    assert_eq!(answer["list"]["head"], answer["commit"]);
    assert_eq!(changes_notices(&mut p), 1);
    assert!(staged(&ws).is_empty());
}

#[test]
fn an_agents_commit_names_its_conversation_in_a_trailer_and_the_persons_does_not() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    let trailer = |ws: &Path| sh(ws, &["log", "-1", "--format=%(trailers:key=Papote-Conversation,valueonly)"]);
    let conversation = |id: &str| json!({ "papote/conversation": { "id": id, "title": "Fix the parser" } });

    write(&ws, "b.txt", "bee\n");
    call(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    call_meta(&mut p, "commit", json!({ "message": "Add bee\n\nCo-authored-by: Ada <ada@example.com>" }), conversation("c_42-x")).unwrap();
    assert_eq!(trailer(&ws), "c_42-x");
    // The message's own trailers stay trailers: one block, the conversation's last.
    assert_eq!(sh(&ws, &["log", "-1", "--format=%(trailers:only,unfold)"]), "Co-authored-by: Ada <ada@example.com>\nPapote-Conversation: c_42-x");
    // Blame names the conversation from the trailer the tool wrote.
    let blame = call(&mut p, "blame", json!({ "path": "b.txt" })).unwrap();
    assert_eq!(blame["rows"][0]["conversation"], "c_42-x", "{blame}");

    // The pane's commit is the person's; an id an address cannot carry is not written.
    write(&ws, "c.txt", "sea\n");
    handler(&mut p, "stage", json!({ "paths": ["c.txt"] })).unwrap();
    ok(&handler(&mut p, "commit", json!({ "message": "Add sea" })).unwrap());
    assert_eq!(trailer(&ws), "");
    write(&ws, "d.txt", "dee\n");
    call(&mut p, "stage", json!({ "paths": ["d.txt"] })).unwrap();
    call_meta(&mut p, "commit", json!({ "message": "Add dee" }), conversation("x\nPapote-Conversation: evil")).unwrap();
    assert_eq!(trailer(&ws), "");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%B"]), "Add dee");
}

#[test]
fn an_agents_amend_that_keeps_the_message_names_its_conversation_once() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    let trailers = |ws: &Path| sh(ws, &["log", "-1", "--format=%(trailers:key=Papote-Conversation,valueonly)"]);
    let conversation = |id: &str| json!({ "papote/conversation": { "id": id, "title": "Fix the parser" } });
    write(&ws, "b.txt", "bee\n");
    call(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    call_meta(&mut p, "commit", json!({ "message": "Add bee" }), conversation("c_1")).unwrap();
    // Another conversation amends it keeping the message: both are named, the commit's lines are both's.
    write(&ws, "c.txt", "sea\n");
    call(&mut p, "stage", json!({ "paths": ["c.txt"] })).unwrap();
    call_meta(&mut p, "commit", json!({ "message": "", "amend": true }), conversation("c_2")).unwrap();
    assert_eq!(trailers(&ws), "c_1\nc_2");
    assert!(sh(&ws, &["log", "-1", "--format=%B"]).starts_with("Add bee\n\n"));
    // The same conversation again: its trailer is not written twice.
    write(&ws, "d.txt", "dee\n");
    call(&mut p, "stage", json!({ "paths": ["d.txt"] })).unwrap();
    call_meta(&mut p, "commit", json!({ "message": "", "amend": true }), conversation("c_2")).unwrap();
    assert_eq!(trailers(&ws), "c_1\nc_2");
}

#[test]
fn an_amend_with_neither_a_message_nor_a_change_staged_is_refused_and_head_stays() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    let head = sh(&ws, &["rev-parse", "HEAD"]);
    let answer = handler(&mut p, "commit", json!({ "message": "", "amend": true })).unwrap();
    assert!(refused(&answer, "nothing-staged").contains("would change nothing"), "{answer}");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD"]), head);
}

#[test]
fn commit_falls_back_to_the_repositorys_own_identity_and_says_what_is_missing() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    sh(&ws, &["add", "b.txt"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "commit", json!({ "message": "Bee" })).unwrap();
    let message = refused(&answer, "no-identity");
    assert!(message.contains("userName and userEmail"), "{message}");
    assert_eq!(answer["missing"], json!(["userName", "userEmail"]));
    settings(&mut p, &json!({ "userName": "Grace" }));
    let answer = handler(&mut p, "commit", json!({ "message": "Bee" })).unwrap();
    refused(&answer, "no-identity");
    assert_eq!(answer["missing"], json!(["userEmail"]));
    sh(&ws, &["config", "user.email", "local@example.com"]);
    ok(&handler(&mut p, "commit", json!({ "message": "Bee" })).unwrap());
    // The settings come first; the repository's config fills what they leave out.
    assert_eq!(sh(&ws, &["log", "-1", "--format=%an <%ae>"]), "Grace <local@example.com>");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
}

#[test]
fn commit_is_refused_for_an_empty_message_or_nothing_staged() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    write(&ws, "a.txt", "changed\n");
    let head = sh(&ws, &["rev-parse", "HEAD"]);
    refused(&handler(&mut p, "commit", json!({ "message": "  \n " })).unwrap(), "empty-message");
    // Unstaged changes are not a commit.
    refused(&handler(&mut p, "commit", json!({ "message": "Change" })).unwrap(), "nothing-staged");
    refused(&handler(&mut p, "commit", json!({ "message": "Bad\0message" })).unwrap(), "invalid-message");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD"]), head);
    assert!(handler(&mut p, "commit", json!({})).is_err());
    assert!(handler(&mut p, "commit", json!({ "message": "x", "all": true })).unwrap_err().contains("unknown argument"));
    assert_eq!(changes_notices(&mut p), 0);
}

#[test]
fn commit_is_refused_during_an_operation_and_with_conflicts() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "other"]);
    commit(&ws, "a.txt", "main's\n", "Main");
    sh(&ws, &["switch", "-q", "other"]);
    commit(&ws, "a.txt", "other's\n", "Other");
    sh_any(&ws, &["merge", "main"]);
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    let answer = handler(&mut p, "commit", json!({ "message": "Merge" })).unwrap();
    refused(&answer, "operation");
    assert_eq!(answer["operation"]["kind"], "merge");
    // Staging goes on: it is how a conflict is resolved.
    write(&ws, "a.txt", "resolved\n");
    ok(&handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap());
    sh(&ws, &["merge", "--abort"]);

    // A conflict without an operation: a stash applied over a change.
    sh(&ws, &["switch", "-q", "main"]);
    write(&ws, "a.txt", "stashed\n");
    sh(&ws, &["stash", "-q"]);
    commit(&ws, "a.txt", "newer\n", "Newer");
    sh_any(&ws, &["stash", "pop"]);
    let answer = handler(&mut p, "commit", json!({ "message": "Pop" })).unwrap();
    refused(&answer, "conflicts");
    assert_eq!(answer["files"], json!(["a.txt"]));
}

#[test]
fn a_conflicted_file_with_markers_left_is_never_staged_by_path_folder_or_all() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "other"]);
    commit(&ws, "src/x.txt", "main's\n", "Main");
    sh(&ws, &["switch", "-q", "other"]);
    commit(&ws, "src/x.txt", "other's\n", "Other");
    sh_any(&ws, &["merge", "main"]);
    write(&ws, "b.txt", "bee\n");
    let mut p = plugin(&lab);
    for params in [json!({ "paths": ["src/x.txt"] }), json!({ "paths": ["src"] }), json!({ "paths": ["src/"] }), json!({ "all": true })] {
        let answer = handler(&mut p, "stage", params.clone()).unwrap();
        let message = refused(&answer, "markers");
        assert!(message.contains("src/x.txt"), "{params}: {message}");
        assert_eq!(answer["files"], json!(["src/x.txt"]));
    }
    assert!(call(&mut p, "stage", json!({ "all": true })).unwrap_err().starts_with("markers:"));
    assert!(!staged(&ws).iter().any(|l| l.ends_with("b.txt")), "stage all staged b.txt");
    // Another path, outside the conflict, still stages; and once resolved, the file does too.
    ok(&handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap());
    write(&ws, "src/x.txt", "both\n");
    ok(&handler(&mut p, "stage", json!({ "paths": ["src"] })).unwrap());
    assert!(sh(&ws, &["diff", "--name-only", "--diff-filter=U"]).is_empty(), "the conflict is resolved");
}

#[test]
fn commit_amends_the_last_commit_and_runs_no_hook_and_no_signing() {
    let lab = repo();
    let ws = lab.ws();
    let hook = "#!/bin/sh\necho ran >> hook-ran.txt\nexit 1\n";
    for name in ["pre-commit", "commit-msg", "post-commit"] {
        write(&ws, &format!(".git/hooks/{name}"), hook);
    }
    sh(&ws, &["config", "commit.gpgsign", "true"]);
    let before = sh(&ws, &["rev-list", "--count", "HEAD"]);
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    // Nothing staged: an amend may still change the message.
    let answer = handler(&mut p, "commit", json!({ "message": "First, reworded", "amend": true })).unwrap();
    ok(&answer);
    assert_eq!(answer["amended"], true);
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), before);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "First, reworded");
    assert!(!ws.join("hook-ran.txt").exists(), "a hook ran");

    write(&ws, "b.txt", "bee\n");
    ok(&handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap());
    ok(&handler(&mut p, "commit", json!({ "message": "Two\n\nWith a body" })).unwrap());
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), "2");
    assert!(!ws.join("hook-ran.txt").exists());

    // Amending with no message takes what is staged and keeps the last commit's message whole.
    write(&ws, "c.txt", "sea\n");
    ok(&handler(&mut p, "stage", json!({ "paths": ["c.txt"] })).unwrap());
    let kept = handler(&mut p, "commit", json!({ "message": " ", "amend": true })).unwrap();
    ok(&kept);
    assert_eq!((kept["amended"].clone(), kept["summary"].clone()), (json!(true), json!("Two")));
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), "2");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%B"]), "Two\n\nWith a body");
    assert!(sh(&ws, &["show", "--name-only", "--format=", "HEAD"]).contains("c.txt"));
    assert!(!ws.join("hook-ran.txt").exists());
}

#[test]
fn commit_makes_the_first_commit_of_a_new_repository() {
    let lab = TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q"]);
    write(&ws, "one.txt", "1\n");
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    refused(&handler(&mut p, "commit", json!({ "message": "First" })).unwrap(), "nothing-staged");
    refused(&handler(&mut p, "commit", json!({ "message": "First", "amend": true })).unwrap(), "no-commits");
    handler(&mut p, "stage", json!({ "all": true })).unwrap();
    let answer = handler(&mut p, "commit", json!({ "message": "First" })).unwrap();
    ok(&answer);
    assert_eq!(sh(&ws, &["log", "--format=%s"]), "First");
    assert_eq!(answer["list"]["unborn"], false);
}

#[test]
fn the_agents_tools_do_the_same_and_say_a_refusal_as_an_error() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));

    let answer = call(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(answer["ok"], true);
    assert_eq!(staged(&ws), ["A b.txt"]);
    assert_eq!(changes_notices(&mut p), 1);
    let error = call(&mut p, "stage", json!({ "paths": ["nope.txt"] })).unwrap_err();
    assert!(error.starts_with("not-found:"), "{error}");
    let answer = call(&mut p, "unstage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(answer["ok"], true);
    assert!(staged(&ws).is_empty());
    call(&mut p, "stage", json!({ "all": true })).unwrap();

    assert!(call(&mut p, "commit", json!({ "message": " " })).unwrap_err().starts_with("empty-message:"));
    assert!(call(&mut p, "commit", json!({})).unwrap_err().contains("message"));
    let answer = call(&mut p, "commit", json!({ "message": "Bee" })).unwrap();
    assert_eq!(answer["summary"], "Bee");
    assert!(call(&mut p, "commit", json!({ "message": "Again" })).unwrap_err().starts_with("nothing-staged:"));
    assert!(call(&mut p, "stage", json!({ "paths": "b.txt" })).unwrap_err().contains("array"));
}

#[test]
fn the_manifest_lists_the_tools_confirms_the_writes_and_declares_the_token_and_settings() {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    let tools = manifest["tools"].as_object().unwrap();
    let mut listed: Vec<&str> = tools.keys().map(String::as_str).collect();
    let mut names: Vec<&str> = crate::tools::NAMES.to_vec();
    listed.sort_unstable();
    names.sort_unstable();
    assert_eq!(listed, names);
    let described: Vec<String> = crate::tools::tools().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(described, crate::tools::NAMES);
    // The sizes: the writes ask under the default level (medium or large), the reads never.
    let mut sized: Vec<&str> = tools.iter().filter(|(_, t)| t.get("size").is_some()).map(|(n, _)| n.as_str()).collect();
    // Sorted: the manifest's object keeps its file's order under serde_json's `preserve_order`.
    sized.sort_unstable();
    assert_eq!(sized, ["commit", "create_pull_request", "push", "stage", "unstage"]);
    for tool in ["push", "create_pull_request"] {
        assert_eq!(tools[tool]["size"], "large", "{tool}");
    }
    // GitHub's API is its own origin, beside the one git itself reaches.
    let network: Vec<&str> = manifest["permissions"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|p| p.starts_with("network:")).collect();
    assert_eq!(network, ["network:https://github.com", "network:https://api.github.com"]);
    for tool in ["stage", "unstage", "commit"] {
        assert_eq!(tools[tool]["size"], "medium", "{tool}");
    }
    assert!(manifest.get("confirm").is_none(), "confirm is replaced by the tools' sizes");
    let secrets: Vec<&Value> =
        manifest["permissions"].as_array().unwrap().iter().filter(|p| p["item"].as_str().is_some_and(|i| i.starts_with("secret:"))).collect();
    assert_eq!(secrets.len(), 1);
    assert_eq!(secrets[0]["item"], "secret:token");
    assert_eq!(secrets[0]["label"], "Git token");
    assert_eq!(manifest["settings"]["token"]["type"], "secret");
    for key in ["userName", "userEmail"] {
        assert_eq!(manifest["settings"][key]["type"], "string", "{key}");
    }
    // `pulls.summary`, the Dashboard's Pull requests panel's, is the 31st, `review.foldTest` the 32nd,
    // `conversation.diff` (See diff in a conversation's menu) the 33rd, `review.share` (the Review
    // pane and screen telling each other) the 34th, `review.started` (the reviews begun) the 35th,
    // `pull.show_changes` (a pull request's pill) the 36th, `review.ahead` (the Branches rows' commits) the 37th.
    assert_eq!(crate::handlers::NAMES.len(), 37);
}
