//! The Dashboard's Pull requests panel (`dashboard.panel` `pulls`, `views/panels/pulls.ts`): the
//! open pull requests of the repository's GitHub remote with what a glance needs, each one's checks
//! and its unresolved review threads. GitHub's REST API says neither in its list, so this asks its
//! GraphQL API once (`POST https://api.github.com/graphql`, the origin of the plugin's grant), with
//! the Git token by reference as `github.rs` sends it. What the list shows new (a pull request
//! opened, merged or closed, checks ended) is reported to Activity (`observe.rs`). GitHub's words are cut as
//! `github.rs` cuts them, and a page's address is github.com's.
//!
//! `pulls.summary {}` answers `{ state: "ok", repository, pulls: [{ number, title, author, url,
//! draft, checks, unresolved, threadsMore }], total }`, newest first, at most [`SHOWN`]; `checks` is
//! `passing`, `failing`, `pending`, `none` (no check ran) or `unknown` (the token may not read
//! them); `unresolved` is null when the token may not read the threads. Else `{ state, message }`,
//! `state` one of `no-github` (no remote on github.com over https), `no-token`, `credentials` (the
//! token was refused, or cannot be read), `not-found`, `unreachable` (no answer, a rate limit,
//! GitHub's own error) or `failed` (git could not read the remotes, an answer this cannot read).

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::git::Git;
use crate::github::{self, Repository};
use crate::host::{HttpRequest, HttpResponse};
use crate::pr_states;
use crate::review::github_remote;

/// The handler.
pub const NAME: &str = "pulls.summary";
/// The most pull requests one answer lists.
pub const SHOWN: u64 = 20;
/// The review threads read per pull request; past them `threadsMore` says the count is a floor.
pub const THREADS: u64 = 100;

/// One request for the open pull requests, newest first, with each one's last commit's checks and
/// its review threads.
const QUERY: &str = "query($owner:String!,$name:String!,$first:Int!){repository(owner:$owner,name:$name){pullRequests(states:OPEN,first:$first,orderBy:{field:CREATED_AT,direction:DESC}){totalCount nodes{number title url isDraft baseRefName headRefName headRefOid author{login} commits(last:1){nodes{commit{statusCheckRollup{state}}}} reviewThreads(first:100){totalCount nodes{isResolved}}}}}}";

/// `POST /graphql` for the open pull requests of `repository`.
pub fn request(repository: &Repository) -> HttpRequest {
    let variables = json!({ "owner": repository.owner, "name": repository.name, "first": SHOWN });
    github::request(format!("{}/graphql", github::API), Some(json!({ "query": QUERY, "variables": variables })), github::READ_MS)
}

fn said(state: &str, message: impl Into<String>) -> Value {
    json!({ "state": state, "message": message.into() })
}

/// Why the remote names no GitHub repository (`review::github_remote`'s refusal), as the panel's
/// state: none on github.com, or git could not read the remotes.
fn from_remote(refusal: &Value) -> Value {
    let state = match refusal["reason"].as_str().unwrap_or_default() {
        "not-github" | "two-repositories" | "no-remote" => "no-github",
        _ => "failed",
    };
    said(state, refusal["message"].as_str().unwrap_or_default())
}

/// GitHub's refusal or silence (`github::failure`, `github::unanswered`) as the panel's state.
fn from_github(refusal: &Value) -> Value {
    let state = match refusal["reason"].as_str().unwrap_or_default() {
        "credentials" => "credentials",
        "not-found" => "not-found",
        _ => "unreachable",
    };
    said(state, refusal["message"].as_str().unwrap_or_default())
}

/// The state of the checks of a pull request's last commit, from its `statusCheckRollup`.
pub fn checks(rollup: &Value) -> &'static str {
    match rollup["state"].as_str() {
        Some("SUCCESS") => "passing",
        Some("FAILURE" | "ERROR") => "failing",
        Some("PENDING" | "EXPECTED") => "pending",
        _ => "none",
    }
}

/// The pull requests (by their place in the list) whose `field` GitHub refused to give, from the
/// `errors` of a partial answer: each error's `path` names the node and the field.
fn refused_fields(body: &Value, field: &str) -> Vec<u64> {
    let errors = body["errors"].as_array().into_iter().flatten();
    errors
        .filter_map(|error| {
            let path = error["path"].as_array()?;
            let at = path.iter().position(|part| part == "nodes")?;
            let index = path.get(at + 1)?.as_u64()?;
            path.iter().any(|part| part == field).then_some(index)
        })
        .collect()
}

fn row(node: &Value, index: u64, body: &Value, repository: &Repository) -> Option<Value> {
    let number = node["number"].as_u64()?;
    let threads = &node["reviewThreads"];
    let unresolved = match threads["nodes"].as_array() {
        Some(list) if !refused_fields(body, "reviewThreads").contains(&index) => json!(list.iter().filter(|t| t["isResolved"] == json!(false)).count()),
        _ => Value::Null,
    };
    let checks = if refused_fields(body, "statusCheckRollup").contains(&index) || refused_fields(body, "commits").contains(&index) {
        "unknown"
    } else {
        checks(&node["commits"]["nodes"][0]["commit"]["statusCheckRollup"])
    };
    Some(json!({
        "number": number,
        "title": github::said(node["title"].as_str().unwrap_or_default()),
        // A deleted account is GitHub's "ghost".
        "author": github::said(node["author"]["login"].as_str().unwrap_or("ghost")),
        "url": github::page(&node["url"], repository, number),
        "draft": node["isDraft"].as_bool().unwrap_or(false),
        "checks": checks,
        "unresolved": unresolved,
        "threadsMore": threads["totalCount"].as_u64().is_some_and(|total| total > THREADS),
    }))
}

/// What GitHub's GraphQL `errors` mean when it gave no list.
fn refused_by_errors(body: &Value, repository: &Repository) -> Value {
    let slug = repository.slug();
    let errors = body["errors"].as_array();
    let words: Vec<&str> = errors.into_iter().flatten().filter_map(|e| e["message"].as_str()).collect();
    let github_said = if words.is_empty() { String::new() } else { format!(" GitHub said: {}", github::said(&words.join("; "))) };
    match errors.and_then(|list| list.first()).and_then(|e| e["type"].as_str()) {
        Some("NOT_FOUND") => said(
            "not-found",
            format!("GitHub has no repository {slug}, or the Git token has no access to it: check the remote's URL and the repositories the token reaches"),
        ),
        Some("FORBIDDEN" | "INSUFFICIENT_SCOPES") => said(
            "credentials",
            format!("the Git token may not read the pull requests of {slug}: give it the pull requests: read permission on this repository.{github_said}"),
        ),
        Some("RATE_LIMITED") => said("unreachable", format!("GitHub's rate limit is reached: wait before trying again.{github_said}")),
        Some(_) => said("failed", format!("GitHub could not list the pull requests of {slug}.{github_said}")),
        None => said("failed", format!("GitHub's answer is not a list of the pull requests of {slug}")),
    }
}

/// The answer to [`request`], as the panel draws it.
pub fn summary(response: &HttpResponse, repository: &Repository) -> Value {
    if response.status != 200 {
        return from_github(&github::failure(response, repository));
    }
    let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    let list = &body["data"]["repository"]["pullRequests"];
    let Some(nodes) = list["nodes"].as_array() else {
        return refused_by_errors(&body, repository);
    };
    let pulls: Vec<Value> = (0u64..).zip(nodes).filter_map(|(index, node)| row(node, index, &body, repository)).collect();
    let total = list["totalCount"].as_u64().unwrap_or(pulls.len() as u64);
    json!({ "state": "ok", "repository": repository.slug(), "pulls": pulls, "total": total })
}

/// The handler `pulls.summary {}`, in the folder `git` runs in. `turns`: the pills' next read
/// ([`pr_states::Turns`]).
pub fn call(git: &mut Git, params: &Value, turns: &mut pr_states::Turns) -> Result<Value, String> {
    Args::new(params).only(&[])?;
    let repository = match github_remote(git, None) {
        Ok((_, _, repository)) => repository,
        Err(refusal) => return Ok(from_remote(&refusal)),
    };
    let response = match git.http(&request(&repository)) {
        Ok(response) => response,
        // The runner's words when the secret is not set: nothing to sign in with.
        Err(error) if error.contains("has no value") => {
            return Ok(said("no-token", "the Git token is not set: set it in the Git plugin's settings to list this repository's pull requests"));
        }
        Err(error) => return Ok(from_github(&github::unanswered(&error, false))),
    };
    let answer = summary(&response, &repository);
    // The conversations' pull request pills follow what the panel just read ([`pr_states::refresh`]).
    if answer["state"] == json!("ok") {
        pr_states::refresh(git, &repository, &answer["pulls"], turns);
    }
    // What the list shows new is reported to Activity (`observe.rs`); never fails the panel.
    if answer["state"] == json!("ok") {
        crate::observe::observe(git, &repository, &response);
    }
    Ok(answer)
}
