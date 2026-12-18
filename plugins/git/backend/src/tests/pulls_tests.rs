//! `pulls.summary` (`pulls.rs`), the Dashboard's Pull requests panel: the GraphQL request GitHub
//! gets, what its answers mean, and the handler through the protocol. GitHub's API is scripted by
//! `pull_request_tests.rs`'s rig, so no test reaches the network and none holds a token.

use serde_json::{Value, json};

use super::pull_request_tests::{answer, rig};
use super::push_tests::with_github;
use super::{handler, plugin, repo, sh};
use crate::github::Repository;
use crate::host::HttpResponse;
use crate::pulls::{self, checks, summary};

fn ada() -> Repository {
    Repository { owner: "ada".to_owned(), name: "x".to_owned() }
}

fn response(status: u16, body: Value) -> HttpResponse {
    HttpResponse { status, body: body.to_string().into_bytes() }
}

/// A pull request node as GitHub's GraphQL API gives it.
fn node(number: u64, rollup: Value, threads: &[bool], total: u64) -> Value {
    json!({
        "number": number,
        "title": format!("Fix\n{number}"),
        "url": format!("https://github.com/ada/x/pull/{number}"),
        "isDraft": number == 2,
        "author": { "login": "bob" },
        "commits": { "nodes": [{ "commit": { "statusCheckRollup": rollup } }] },
        "reviewThreads": { "totalCount": total, "nodes": threads.iter().map(|r| json!({ "isResolved": r })).collect::<Vec<_>>() },
    })
}

fn listed(nodes: Vec<Value>, total: u64) -> Value {
    json!({ "data": { "repository": { "pullRequests": { "totalCount": total, "nodes": nodes } } } })
}

#[test]
fn the_request_asks_graphql_for_the_open_pull_requests_with_the_token_by_reference() {
    let request = pulls::request(&ada());
    assert!(request.url.ends_with("/graphql"), "{}", request.url);
    let body = request.json.unwrap();
    assert_eq!(body["variables"], json!({ "owner": "ada", "name": "x", "first": pulls::SHOWN }));
    let query = body["query"].as_str().unwrap();
    assert!(query.contains("states:OPEN") && query.contains("statusCheckRollup") && query.contains("isResolved"), "{query}");
    assert!(request.headers.iter().any(|(name, value)| name == "Authorization" && value == "Bearer secret:git/token"));
}

#[test]
fn checks_are_passing_failing_pending_or_none() {
    let state = |s: &str| checks(&json!({ "state": s }));
    assert_eq!(
        [state("SUCCESS"), state("FAILURE"), state("ERROR"), state("PENDING"), state("EXPECTED")],
        ["passing", "failing", "failing", "pending", "pending"]
    );
    assert_eq!(checks(&Value::Null), "none");
}

#[test]
fn each_pull_request_has_its_checks_and_unresolved_threads() {
    let nodes = vec![
        node(1, json!({ "state": "SUCCESS" }), &[true, false, false], 3),
        node(2, Value::Null, &[], 0),
        node(3, json!({ "state": "FAILURE" }), &[false], 140),
        json!({ "title": "no number" }),
        json!({ "number": 4, "title": "elsewhere", "url": "https://evil.example/4", "author": null }),
    ];
    let got = summary(&response(200, listed(nodes, 7)), &ada());
    assert_eq!((got["state"].clone(), got["repository"].clone(), got["total"].clone()), (json!("ok"), json!("ada/x"), json!(7)));
    let pulls = got["pulls"].as_array().unwrap();
    assert_eq!(pulls.len(), 4, "a node with no number is dropped: {got}");
    assert_eq!(
        pulls[0],
        json!({ "number": 1, "title": "Fix 1", "author": "bob", "url": "https://github.com/ada/x/pull/1", "draft": false, "checks": "passing", "unresolved": 2, "threadsMore": false })
    );
    assert_eq!((pulls[1]["checks"].clone(), pulls[1]["unresolved"].clone(), pulls[1]["draft"].clone()), (json!("none"), json!(0), json!(true)));
    assert_eq!((pulls[2]["checks"].clone(), pulls[2]["threadsMore"].clone()), (json!("failing"), json!(true)));
    assert_eq!((pulls[3]["url"].clone(), pulls[3]["author"].clone()), (json!("https://github.com/ada/x/pull/4"), json!("ghost")));
}

#[test]
fn a_field_the_token_may_not_read_is_unknown_not_none() {
    let mut body = listed(vec![node(1, Value::Null, &[], 0), node(2, Value::Null, &[], 0)], 2);
    body["errors"] = json!([
        { "type": "FORBIDDEN", "message": "Resource not accessible", "path": ["repository", "pullRequests", "nodes", 1, "commits", "nodes", 0, "commit", "statusCheckRollup"] },
        { "type": "FORBIDDEN", "message": "Resource not accessible", "path": ["repository", "pullRequests", "nodes", 0, "reviewThreads"] },
    ]);
    let got = summary(&response(200, body), &ada());
    assert_eq!((got["pulls"][0]["checks"].clone(), got["pulls"][0]["unresolved"].clone()), (json!("none"), Value::Null));
    assert_eq!((got["pulls"][1]["checks"].clone(), got["pulls"][1]["unresolved"].clone()), (json!("unknown"), json!(0)));
}

#[test]
fn githubs_refusals_are_said_as_the_panels_states() {
    let state = |status: u16, body: Value| summary(&response(status, body), &ada())["state"].as_str().unwrap().to_owned();
    assert_eq!(state(401, json!({ "message": "Bad credentials" })), "credentials");
    assert_eq!(state(403, json!({ "message": "API rate limit exceeded" })), "unreachable");
    assert_eq!(state(502, json!({})), "unreachable");
    let errors = |kind: &str| json!({ "data": { "repository": null }, "errors": [{ "type": kind, "message": "no" }] });
    assert_eq!(state(200, errors("NOT_FOUND")), "not-found");
    assert_eq!(state(200, errors("INSUFFICIENT_SCOPES")), "credentials");
    assert_eq!(state(200, errors("RATE_LIMITED")), "unreachable");
    assert_eq!(state(200, errors("SOMETHING")), "failed");
    assert_eq!(state(200, json!({ "x": 1 })), "failed");
    let said = summary(&response(200, errors("FORBIDDEN")), &ada());
    assert!(said["message"].as_str().unwrap().contains("GitHub said: no"), "{said}");
}

#[test]
fn the_handler_lists_the_pull_requests_of_origin_on_github() {
    let lab = with_github();
    let (mut p, seen, _) = rig(&lab, false, vec![answer(200, listed(vec![node(5, json!({ "state": "PENDING" }), &[false], 1)], 1))]);
    let got = handler(&mut p, "pulls.summary", json!({})).unwrap();
    assert_eq!(
        (got["state"].clone(), got["pulls"][0]["checks"].clone(), got["pulls"][0]["unresolved"].clone()),
        (json!("ok"), json!("pending"), json!(1)),
        "{got}"
    );
    assert_eq!(seen.borrow().len(), 1);
    assert!(handler(&mut p, "pulls.summary", json!({ "x": 1 })).unwrap_err().contains("x"));
}

#[test]
fn no_token_and_no_answer_are_states_of_their_own() {
    let lab = with_github();
    let unset = Err("the secret git/token has no value".to_owned());
    let silent = Err("the connection was refused".to_owned());
    let (mut p, _, _) = rig(&lab, false, vec![unset, silent]);
    let none = handler(&mut p, "pulls.summary", json!({})).unwrap();
    assert_eq!(none["state"], "no-token", "{none}");
    assert_eq!(handler(&mut p, "pulls.summary", json!({})).unwrap()["state"], "unreachable");
}

#[test]
fn a_remote_off_github_or_no_repository_is_said_without_asking_github() {
    let lab = repo();
    let mut p = plugin(&lab);
    let none = handler(&mut p, "pulls.summary", json!({})).unwrap();
    assert_eq!(none["state"], "no-github", "no remote at all: {none}");
    sh(&lab.ws(), &["remote", "add", "origin", "git@github.com:ada/x.git"]);
    assert_eq!(handler(&mut p, "pulls.summary", json!({})).unwrap()["state"], "no-github");

    let empty = super::TempDir::new();
    let mut q = plugin(&empty);
    let refused = handler(&mut q, "pulls.summary", json!({})).unwrap();
    assert_eq!(refused["state"], "not-repository", "{refused}");
}
