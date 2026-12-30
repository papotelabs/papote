//! The Review panel's backend (`review.rs`): the three kinds of source, the marks and their
//! persistence, and the modified-since-review rule, through the protocol on real temporary
//! repositories. A pull request's GitHub request cannot be made here: its parsing is tested on
//! GitHub's own JSON, its fetch against a local remote, and its review once fetched.

use serde_json::{Value, json};

use super::{NativeHost, TempDir, handler, plugin, repo, sh, write};
use crate::git::Git;
use crate::github::{self, Repository};
use crate::host::HttpResponse;
use crate::review::{self, Source, parse_source, pull_refs, review_state};

/// `main` has a.txt and a moved-on c.txt; `feature` changed a.txt and added b.txt from the commit `main` had before c.txt.
fn lab() -> TempDir {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "feature"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\n");
    write(&ws, "b.txt", "b\n");
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Feature"]);
    sh(&ws, &["checkout", "-q", "main"]);
    write(&ws, "c.txt", "main only\n");
    sh(&ws, &["add", "-A"]);
    sh(&ws, &["commit", "-q", "-m", "Main moves on"]);
    lab
}

fn branches() -> Value {
    json!({ "kind": "branches", "base": "main", "head": "feature" })
}

fn open(p: &mut super::Rig, source: Value) -> Value {
    handler(p, "review.open", json!({ "source": source })).unwrap()
}

fn states(answer: &Value) -> Vec<String> {
    answer["files"].as_array().unwrap().iter().map(|f| format!("{}:{}", f["path"].as_str().unwrap(), f["review"].as_str().unwrap())).collect()
}

fn mark(p: &mut super::Rig, source: Value, path: &str, reviewed: bool) -> Value {
    handler(p, "review.mark", json!({ "source": source, "path": path, "reviewed": reviewed })).unwrap()
}

#[test]
fn two_branches_list_their_files_from_the_merge_base_with_counts_and_states() {
    let lab = lab();
    let mut p = plugin(&lab);
    let a = open(&mut p, branches());
    assert_eq!(a["state"], "ok", "{a}");
    assert_eq!(states(&a), ["a.txt:unreviewed", "b.txt:unreviewed"], "c.txt is main's own");
    assert_eq!((a["files"][0]["added"].clone(), a["files"][0]["letter"].clone()), (json!(1), json!("M")));
    assert_eq!(a["files"][1]["letter"], "A");
    assert_eq!(a["counts"], json!({ "unreviewed": 2, "reviewed": 0, "modified": 0 }));
    assert_eq!(a["key"], "branches:main...feature");
    assert_eq!(a["mergeBase"], sh(&lab.ws(), &["merge-base", "main", "feature"]).as_str());
    assert_eq!(a["files"][0]["id"], sh(&lab.ws(), &["rev-parse", "feature:a.txt"]).as_str());
}

#[test]
fn a_file_is_marked_and_unmarked_and_the_mark_survives_a_restart() {
    let lab = lab();
    let mut p = plugin(&lab);
    let marked = mark(&mut p, branches(), "a.txt", true);
    assert_eq!((marked["state"].clone(), marked["review"].clone()), (json!("ok"), json!("reviewed")), "{marked}");
    assert_eq!(states(&open(&mut p, branches())), ["a.txt:reviewed", "b.txt:unreviewed"]);
    assert!(lab.ws().join(".git/papote-review.json").is_file());

    // A new plugin knows nothing in memory: the mark is read from the repository.
    let mut again = plugin(&lab);
    let a = open(&mut again, branches());
    assert_eq!(states(&a), ["a.txt:reviewed", "b.txt:unreviewed"]);
    assert_eq!(a["counts"]["reviewed"], 1);
    // Another review of the same repository has its own marks.
    let other = open(&mut again, json!({ "kind": "branches", "base": "main", "head": "refs/heads/feature" }));
    assert_eq!(other["counts"]["reviewed"], 0, "{other}");

    let unmarked = mark(&mut again, branches(), "a.txt", false);
    assert_eq!(unmarked["review"], "unreviewed");
    assert_eq!(states(&open(&mut plugin(&lab), branches())), ["a.txt:unreviewed", "b.txt:unreviewed"]);
}

#[test]
fn a_reviewed_file_that_changed_is_modified_until_marked_again() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    mark(&mut p, branches(), "a.txt", true);
    mark(&mut p, branches(), "b.txt", true);

    sh(&ws, &["checkout", "-q", "feature"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\nfive\n");
    sh(&ws, &["commit", "-q", "-am", "More"]);
    sh(&ws, &["checkout", "-q", "main"]);

    let a = open(&mut p, branches());
    assert_eq!(states(&a), ["a.txt:modified", "b.txt:reviewed"]);
    assert_eq!(a["counts"], json!({ "unreviewed": 0, "reviewed": 1, "modified": 1 }));
    // Reading never changes the marks: it is still modified, and still reported.
    assert_eq!(states(&open(&mut plugin(&lab), branches()))[0], "a.txt:modified");

    mark(&mut p, branches(), "a.txt", true);
    assert_eq!(states(&open(&mut p, branches())), ["a.txt:reviewed", "b.txt:reviewed"]);
}

#[test]
fn the_working_folder_is_reviewed_against_a_branch_with_untracked_files_and_content_hashes() {
    let lab = lab();
    let ws = lab.ws();
    let folder = json!({ "kind": "folder", "base": "main" });
    write(&ws, "a.txt", "one\ntwo\nthree\nlocal\n");
    write(&ws, "u.txt", "x\ny\n");
    let mut p = plugin(&lab);
    let a = open(&mut p, folder.clone());
    assert_eq!(a["state"], "ok", "{a}");
    assert_eq!(a["key"], "folder::main");
    assert_eq!(states(&a), ["a.txt:unreviewed", "u.txt:unreviewed"]);
    assert_eq!((a["files"][1]["untracked"].clone(), a["files"][1]["added"].clone()), (json!(true), json!(2)));
    assert_eq!(a["files"][0]["id"], sh(&ws, &["hash-object", "a.txt"]).as_str());

    mark(&mut p, folder.clone(), "a.txt", true);
    mark(&mut p, folder.clone(), "u.txt", true);
    assert_eq!(states(&open(&mut plugin(&lab), folder.clone())), ["a.txt:reviewed", "u.txt:reviewed"]);

    write(&ws, "u.txt", "x\ny\nz\n");
    assert_eq!(states(&open(&mut p, folder.clone())), ["a.txt:reviewed", "u.txt:modified"]);
    // A file removed from the working folder is a different identity too.
    std::fs::remove_file(ws.join("u.txt")).unwrap();
    assert_eq!(states(&open(&mut p, folder.clone())), ["a.txt:reviewed"]);

    let file = handler(&mut p, "review.file", json!({ "source": folder, "path": "a.txt" })).unwrap();
    assert_eq!((file["a"]["ref"].clone(), file["b"]["ref"].clone(), file["added"].clone()), (json!("commit"), json!("worktree"), json!(1)), "{file}");
    assert_eq!((file["review"].clone(), file["head"].clone()), (json!("reviewed"), Value::Null));
}

#[test]
fn a_mark_is_refused_when_the_file_changed_since_it_was_shown() {
    let lab = lab();
    let mut p = plugin(&lab);
    let shown = open(&mut p, branches())["files"][0]["id"].as_str().unwrap().to_owned();
    let stale =
        handler(&mut p, "review.mark", json!({ "source": branches(), "path": "a.txt", "reviewed": true, "id": "0000000000000000000000000000000000000000" }))
            .unwrap();
    assert_eq!((stale["state"].clone(), stale["reason"].clone()), (json!("refused"), json!("changed")), "{stale}");
    assert_eq!(states(&open(&mut p, branches())), ["a.txt:unreviewed", "b.txt:unreviewed"]);
    let fresh = handler(&mut p, "review.mark", json!({ "source": branches(), "path": "a.txt", "reviewed": true, "id": shown })).unwrap();
    assert_eq!(fresh["state"], "ok", "{fresh}");
    // Unmarking needs no identity, and a request without one still marks.
    assert_eq!(mark(&mut p, branches(), "b.txt", true)["state"], "ok");
    assert_eq!(states(&open(&mut p, branches())), ["a.txt:reviewed", "b.txt:reviewed"]);
}

#[test]
fn a_mark_kept_is_told_to_the_views_and_a_share_is_relayed_as_it_came() {
    let lab = lab();
    let mut p = plugin(&lab);
    let told = |p: &mut super::Rig, name: &str| p.outbox().messages().iter().filter(|m| m.contains(&format!("\"name\":\"{name}\""))).count();
    mark(&mut p, branches(), "a.txt", true);
    let marked = p.outbox().messages().iter().find(|m| m.contains("\"name\":\"review.marked\"")).cloned().unwrap_or_default();
    assert!(marked.contains("\"key\":\"branches:main...feature\"") && marked.contains("\"review\":\"reviewed\""), "{marked}");
    // A refused mark tells nothing.
    handler(&mut p, "review.mark", json!({ "source": branches(), "path": "a.txt", "reviewed": true, "id": "0".repeat(40) })).unwrap();
    assert_eq!(told(&mut p, "review.marked"), 1);

    let shared = json!({ "list": { "filter": { "text": "src", "chip": "all" } } });
    assert_eq!(handler(&mut p, review::SHARE, json!({ "list": shared["list"], "folder": null })).unwrap()["state"], "ok");
    let relayed = p.outbox().messages().iter().find(|m| m.contains("\"name\":\"review.shared\"")).cloned().unwrap_or_default();
    assert!(relayed.contains("\"text\":\"src\"") && !relayed.contains("folder"), "{relayed}");
    // Too much, or not an object, is refused and relays nothing.
    assert!(handler(&mut p, review::SHARE, json!({ "list": "x".repeat(review::SHARE_MAX) })).is_err());
    assert!(review::share(&json!("text")).is_err());
    assert_eq!(told(&mut p, "review.shared"), 1);
}

#[test]
fn paths_with_quotes_or_backslashes_are_quoted_for_hash_object() {
    use crate::review_marks::stdin_path;
    assert_eq!(stdin_path("plain.txt"), "plain.txt");
    assert_eq!(stdin_path("\"quoted.txt"), "\"\\\"quoted.txt\"");
    assert_eq!(stdin_path("a\\b.txt"), "\"a\\\\b.txt\"");
}

#[cfg(unix)]
#[test]
fn a_folder_review_lists_a_file_whose_name_starts_with_a_quote() {
    let lab = lab();
    let ws = lab.ws();
    write(&ws, "\"quoted.txt", "q\n");
    sh(&ws, &["add", "-A"]);
    let mut p = plugin(&lab);
    let a = open(&mut p, json!({ "kind": "folder", "base": "main" }));
    assert_eq!(a["state"], "ok", "{a}");
    assert!(states(&a).contains(&"\"quoted.txt:unreviewed".to_owned()), "{a}");
}

#[test]
fn a_worktree_is_reviewed_on_its_own_marks() {
    let lab = lab();
    let ws = lab.ws();
    // Papote keeps its worktrees out of the main checkout's status the same way.
    write(&ws, ".git/info/exclude", ".papote/\n");
    sh(&ws, &["worktree", "add", "-q", "-b", "papote/fix", ".papote/work/fix", "main"]);
    write(&ws.join(".papote/work/fix"), "w.txt", "in the worktree\n");
    let folder = json!({ "kind": "folder", "base": "main" });
    let mut p = plugin(&lab);

    let a = handler(&mut p, "review.open", json!({ "source": folder, "folder": "fix" })).unwrap();
    assert_eq!((a["key"].clone(), states(&a)), (json!("folder:fix:main"), vec!["w.txt:unreviewed".to_owned()]), "{a}");
    handler(&mut p, "review.mark", json!({ "source": folder, "folder": "fix", "path": "w.txt", "reviewed": true })).unwrap();
    let a = handler(&mut p, "review.open", json!({ "source": folder, "folder": "fix" })).unwrap();
    assert_eq!(states(&a), ["w.txt:reviewed"]);
    // The main checkout has nothing to review and no marks.
    let main = open(&mut p, folder);
    assert!(states(&main).is_empty(), "{main}");
}

#[test]
fn a_files_diff_is_read_from_the_merge_base_with_its_review_state() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    mark(&mut p, branches(), "b.txt", true);
    let file = handler(&mut p, "review.file", json!({ "source": branches(), "path": "a.txt" })).unwrap();
    assert_eq!(file["base"], sh(&ws, &["merge-base", "main", "feature"]).as_str());
    assert_eq!(file["head"], sh(&ws, &["rev-parse", "feature"]).as_str());
    assert_eq!((file["added"].clone(), file["removed"].clone(), file["review"].clone()), (json!(1), json!(0), json!("unreviewed")));
    let b = handler(&mut p, "review.file", json!({ "source": branches(), "path": "b.txt" })).unwrap();
    assert_eq!((b["a"]["ref"].clone(), b["review"].clone()), (json!("empty"), json!("reviewed")));
}

#[test]
fn a_pull_requests_head_and_base_are_fetched_and_reviewed_from_their_merge_base() {
    let lab = lab();
    let ws = lab.ws();
    sh(lab.path(), &["init", "-q", "--bare", "remote.git"]);
    sh(&ws, &["remote", "add", "origin", &lab.path().join("remote.git").display().to_string()]);
    sh(&ws, &["push", "-q", "origin", "main"]);
    sh(&ws, &["push", "-q", "origin", "feature:refs/pull/1/head"]);

    let source = json!({ "kind": "pr", "number": 1 });
    let mut p = plugin(&lab);
    let before = handler(&mut p, "review.file", json!({ "source": source, "path": "a.txt" })).unwrap();
    assert_eq!(before["state"], "missing-ref", "not fetched yet: {before}");

    let mut host = NativeHost::new(&lab);
    let mut git = Git::new(&mut host, "/workspace", vec![], 10_000);
    review::fetch_pull(&mut git, "origin", &[], 1, "main").unwrap();
    let (head, base) = pull_refs(1);
    assert_eq!(sh(&ws, &["rev-parse", &head]), sh(&ws, &["rev-parse", "feature"]));
    assert_eq!(sh(&ws, &["rev-parse", &base]), sh(&ws, &["rev-parse", "main"]));
    let refused = review::fetch_pull(&mut git, "origin", &[], 2, "main").unwrap_err();
    assert_eq!(refused["ok"], false, "{refused}");
    let bad = review::fetch_pull(&mut git, "origin", &[], 1, "a:b").unwrap_err();
    assert_eq!(bad["reason"], "invalid-base");

    let marked = mark(&mut p, source.clone(), "a.txt", true);
    assert_eq!((marked["key"].clone(), marked["review"].clone()), (json!("pr:1"), json!("reviewed")), "{marked}");
    let file = handler(&mut p, "review.file", json!({ "source": source, "path": "a.txt" })).unwrap();
    assert_eq!((file["added"].clone(), file["review"].clone()), (json!(1), json!("reviewed")));
    assert_eq!(file["base"], sh(&ws, &["merge-base", "main", "feature"]).as_str());
    // Without a GitHub remote the pull request cannot be listed or opened: a refusal, not an error.
    let refused = open(&mut p, source);
    assert_eq!((refused["state"].clone(), refused["reason"].clone()), (json!("refused"), json!("not-github")), "{refused}");
    let list = handler(&mut p, "review.pulls", json!({})).unwrap();
    assert_eq!((list["state"].clone(), list["reason"].clone()), (json!("refused"), json!("not-github")), "{list}");
}

fn repository() -> Repository {
    Repository { owner: "ada".to_owned(), name: "x".to_owned() }
}

fn response(status: u16, body: Value) -> HttpResponse {
    HttpResponse { status, body: body.to_string().into_bytes() }
}

#[test]
fn github_pull_requests_are_listed_with_number_title_author_and_branches() {
    let body = json!([
        { "number": 7, "title": "Fix the\nthing", "user": { "login": "bob" }, "draft": true, "html_url": "https://github.com/ada/x/pull/7",
          "head": { "ref": "fix", "sha": "a".repeat(40) }, "base": { "ref": "main" } },
        { "number": 8, "title": "No branches", "user": { "login": "eve" } },
        { "number": 9, "title": "Elsewhere", "user": { "login": "eve" }, "html_url": "https://evil.example/9", "head": { "ref": "w" }, "base": { "ref": "dev" } },
    ]);
    let list = github::pulls(&response(200, body), &repository()).unwrap();
    assert_eq!(list.len(), 2, "a row with no branches is dropped");
    assert_eq!(
        list[0],
        json!({ "number": 7, "title": "Fix the thing", "author": "bob", "head": "fix", "base": "main", "draft": true, "url": "https://github.com/ada/x/pull/7" })
    );
    assert_eq!(list[1]["url"], "https://github.com/ada/x/pull/9", "only github.com's pages are taken");

    let denied = github::pulls(&response(401, json!({ "message": "Bad credentials" })), &repository()).unwrap_err();
    assert_eq!(denied["reason"], "credentials");
    assert!(github::pulls(&response(200, json!({ "x": 1 })), &repository()).is_err());
    let one = github::pull(&response(200, json!({ "number": 7, "head": { "ref": "fix" }, "base": { "ref": "main" } })), &repository(), 7).unwrap();
    assert_eq!(one["base"], "main");
    assert_eq!(github::pull(&response(404, json!({})), &repository(), 7).unwrap_err()["reason"], "not-found");
}

#[test]
fn sources_are_parsed_and_bad_ones_refused() {
    assert_eq!(parse_source(&json!({ "kind": "pr", "number": 12 })), Ok(Source::Pull { number: 12, remote: None, base: None }));
    assert_eq!(parse_source(&branches()), Ok(Source::Branches { base: "main".to_owned(), head: "feature".to_owned(), uncommitted: false }));
    assert_eq!(parse_source(&json!({ "kind": "folder", "base": "main" })), Ok(Source::Folder { base: "main".to_owned() }));
    for bad in [
        json!({}),
        json!({ "kind": "pr", "number": 0 }),
        json!({ "kind": "pr" }),
        json!({ "kind": "folder", "base": "--output=x" }),
        json!({ "kind": "branches", "base": "main" }),
    ] {
        assert!(parse_source(&bad).is_err(), "{bad}");
    }
    let lab = lab();
    let mut p = plugin(&lab);
    assert!(handler(&mut p, "review.mark", json!({ "source": branches(), "path": "a.txt" })).is_err(), "reviewed is required");
    assert!(handler(&mut p, "review.mark", json!({ "source": branches(), "path": "../a.txt", "reviewed": true })).is_err());
    assert!(handler(&mut p, "review.open", json!({ "source": branches(), "x": 1 })).is_err());
    let missing = open(&mut p, json!({ "kind": "branches", "base": "main", "head": "nope" }));
    assert_eq!(missing["state"], "missing-ref");
}

#[test]
fn a_mark_is_read_only_against_what_the_identity_says() {
    assert_eq!(review_state(None, "x"), "unreviewed");
    let entry = json!({ "id": "x", "at": 1 });
    assert_eq!(review_state(Some(&entry), "x"), "reviewed");
    assert_eq!(review_state(Some(&entry), "y"), "modified");
    // A damaged marks file is ignored, not trusted.
    let lab = lab();
    write(&lab.ws(), ".git/papote-review.json", r#"{"reviews":{"branches:main...feature":{"files":"junk"},"x":5}}"#);
    let mut p = plugin(&lab);
    assert_eq!(states(&open(&mut p, branches())), ["a.txt:unreviewed", "b.txt:unreviewed"]);
    assert_eq!(mark(&mut p, branches(), "a.txt", true)["state"], "ok");
}
