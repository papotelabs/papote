//! Auto-merge of `create_pull_request` (`auto_merge.rs`): enabled through GitHub's GraphQL API
//! after the pull request opens, refused by GitHub without failing the tool, not tried for a draft
//! or with `autoMerge: false`. The rig is `pull_request_tests.rs`'s.

use serde_json::{Value, json};

use super::call;
use super::pull_request_tests::{answer, rig, sha, with_fix};
use crate::host::HttpResponse;

/// The answer to a pull request opened at `sha`, with its GraphQL node id.
fn opened_with_node(draft: bool, sha: &str) -> Result<HttpResponse, String> {
    answer(
        201,
        json!({ "number": 9, "node_id": "PR_kwDOabc123", "html_url": "https://github.com/ada/x/pull/9", "draft": draft,
                "base": { "ref": "main" }, "head": { "ref": "fix", "sha": sha } }),
    )
}

fn open(arguments: Value, answers: impl FnOnce(&str) -> Vec<Result<HttpResponse, String>>) -> (Value, Vec<crate::host::HttpRequest>) {
    let lab = with_fix();
    let fix = sha(&lab, "fix");
    let (mut p, seen, _) = rig(&lab, false, answers(&fix));
    let made = call(&mut p, "create_pull_request", arguments).unwrap();
    let seen = seen.borrow().clone();
    (made, seen)
}

#[test]
fn auto_merge_is_enabled_with_a_squash_once_the_pull_request_is_open() {
    let granted =
        answer(200, json!({ "data": { "enablePullRequestAutoMerge": { "pullRequest": { "autoMergeRequest": { "enabledAt": "2026-01-01T00:00:00Z" } } } } }));
    let (made, seen) = open(json!({ "title": "Fix", "base": "main" }), |fix| vec![opened_with_node(false, fix), granted]);
    assert_eq!(made["autoMerge"], json!({ "enabled": true }), "{made}");
    assert_eq!(made["number"], 9);
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].url, "https://api.github.com/graphql");
    let sent = seen[1].json.clone().unwrap();
    assert_eq!(sent["variables"], json!({ "id": "PR_kwDOabc123" }));
    let query = sent["query"].as_str().unwrap();
    assert!(query.contains("enablePullRequestAutoMerge") && query.contains("mergeMethod: SQUASH"), "{query}");
    assert!(seen[1].headers.iter().any(|(n, v)| n == "Authorization" && v == "Bearer secret:git/token"));
}

#[test]
fn a_refusal_of_github_leaves_the_pull_request_open_and_says_why() {
    let refused = answer(
        200,
        json!({ "data": { "enablePullRequestAutoMerge": null }, "errors": [{ "message": "Pull request Auto merge is not allowed for this repository" }] }),
    );
    let (made, _) = open(json!({ "title": "Fix", "base": "main" }), |fix| vec![opened_with_node(false, fix), refused]);
    assert_eq!(made["ok"], true, "{made}");
    assert_eq!(made["autoMerge"], json!({ "enabled": false, "reason": "Pull request Auto merge is not allowed for this repository" }), "{made}");

    let (made, _) =
        open(json!({ "title": "Fix", "base": "main" }), |fix| vec![opened_with_node(false, fix), answer(403, json!({ "message": "Resource not accessible" }))]);
    assert_eq!(made["autoMerge"], json!({ "enabled": false, "reason": "GitHub answered 403: Resource not accessible" }), "{made}");

    let (made, _) =
        open(json!({ "title": "Fix", "base": "main" }), |fix| vec![opened_with_node(false, fix), Err("GitHub's API could not be reached".to_owned())]);
    assert_eq!((made["ok"].as_bool(), made["autoMerge"]["enabled"].as_bool()), (Some(true), Some(false)), "{made}");
}

#[test]
fn a_draft_is_not_tried() {
    let (made, seen) = open(json!({ "title": "Fix", "base": "main", "draft": true }), |fix| vec![opened_with_node(true, fix)]);
    assert_eq!(made["autoMerge"]["enabled"], false, "{made}");
    assert!(made["autoMerge"]["reason"].as_str().unwrap().starts_with("not tried"), "{made}");
    assert_eq!(seen.len(), 1);
    // Even when asked for.
    let (made, seen) = open(json!({ "title": "Fix", "base": "main", "draft": true, "autoMerge": true }), |fix| vec![opened_with_node(true, fix)]);
    assert_eq!(made["autoMerge"]["enabled"], false, "{made}");
    assert_eq!(seen.len(), 1);
}

#[test]
fn the_decision_and_the_answers_read_without_a_repository() {
    use crate::auto_merge::{node_id, outcome, wanted};
    assert_eq!((wanted(None, false), wanted(None, true), wanted(Some(true), true), wanted(Some(false), false)), (true, false, false, false));
    assert_eq!(node_id(&answer(201, json!({ "node_id": "PR_kwDOabc123" })).unwrap()).as_deref(), Some("PR_kwDOabc123"));
    assert_eq!(node_id(&answer(201, json!({ "node_id": "bad id\n" })).unwrap()), None);
    assert_eq!(node_id(&answer(201, json!({})).unwrap()), None);
    let on = answer(200, json!({ "data": { "enablePullRequestAutoMerge": { "pullRequest": { "autoMergeRequest": { "enabledAt": "x" } } } } })).unwrap();
    assert_eq!(outcome(&on), json!({ "enabled": true }));
    let clean = answer(200, json!({ "errors": [{ "message": "Pull request is in clean status" }] })).unwrap();
    assert_eq!(outcome(&clean), json!({ "enabled": false, "reason": "Pull request is in clean status" }));
    let empty = answer(200, json!({ "data": { "enablePullRequestAutoMerge": null } })).unwrap();
    assert_eq!(outcome(&empty)["enabled"], false);
    assert_eq!(outcome(&answer(502, json!({})).unwrap()), json!({ "enabled": false, "reason": "GitHub answered 502" }));
}

#[test]
fn auto_merge_false_is_not_tried() {
    let (made, seen) = open(json!({ "title": "Fix", "base": "main", "autoMerge": false }), |fix| vec![opened_with_node(false, fix)]);
    assert_eq!(made["autoMerge"], json!({ "enabled": false, "reason": "not tried: autoMerge was false" }), "{made}");
    assert_eq!(seen.len(), 1);
}
