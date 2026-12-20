//! Auto-merge for `create_pull_request` (`pull_request.rs`): once the pull request is open, asks
//! GitHub to merge it (squash) as soon as its checks pass, through the GraphQL mutation
//! `enablePullRequestAutoMerge`, sent as the other GitHub calls are (`github.rs`: the same host
//! request, the Git token by reference, https only).
//!
//! A refusal never fails the tool: the pull request is open, and the answer's `autoMerge` says
//! `{ "enabled": false, "reason": … }` (the setting off on the repository, a missing permission, a
//! pull request already mergeable, a network error, or why it was not tried).

use serde_json::{Value, json};

use crate::git::Git;
use crate::github::{API, READ_MS, request, said};
use crate::host::HttpResponse;

const MUTATION: &str =
    "mutation($id: ID!) { enablePullRequestAutoMerge(input: { pullRequestId: $id, mergeMethod: SQUASH }) { pullRequest { autoMergeRequest { enabledAt } } } }";

/// Whether to try: what the caller asked, else yes for a pull request that is not a draft (a draft
/// cannot auto-merge).
pub fn wanted(asked: Option<bool>, draft: bool) -> bool {
    asked.unwrap_or(!draft) && !draft
}

/// The pull request's GraphQL node id, from the REST answer that opened it.
pub fn node_id(response: &HttpResponse) -> Option<String> {
    let body: Value = serde_json::from_slice(&response.body).ok()?;
    body["node_id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 200 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'=')))
        .map(str::to_owned)
}

fn disabled(reason: impl Into<String>) -> Value {
    json!({ "enabled": false, "reason": reason.into() })
}

/// What GitHub's answer to the mutation means: `{ enabled }` with a `reason` when it is false.
pub fn outcome(response: &HttpResponse) -> Value {
    let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    let errors: Vec<&str> = body["errors"].as_array().into_iter().flatten().filter_map(|e| e["message"].as_str()).collect();
    if !errors.is_empty() {
        return disabled(said(&errors.join("; ")));
    }
    if response.status == 200 && !body["data"]["enablePullRequestAutoMerge"]["pullRequest"]["autoMergeRequest"].is_null() {
        return json!({ "enabled": true });
    }
    let words = said(body["message"].as_str().unwrap_or_default());
    match (response.status, words.is_empty()) {
        (200, _) => disabled("GitHub did not say that auto-merge was enabled"),
        (status, true) => disabled(format!("GitHub answered {status}")),
        (status, false) => disabled(format!("GitHub answered {status}: {words}")),
    }
}

/// Asks GitHub to auto-merge the pull request (squash) when `wanted`; the answer's `autoMerge`.
/// Never an error: the pull request is open whatever happens here.
pub fn enable(git: &mut Git, wanted: bool, draft: bool, node: Option<&str>) -> Value {
    if draft {
        return disabled("not tried: a draft pull request cannot auto-merge");
    }
    if !wanted {
        return disabled("not tried: autoMerge was false");
    }
    let Some(node) = node else {
        return disabled("not tried: GitHub's answer did not give the pull request's node id");
    };
    let body = json!({ "query": MUTATION, "variables": { "id": node } });
    match git.http(&request(format!("{API}/graphql"), Some(body), READ_MS)) {
        Ok(response) => outcome(&response),
        Err(error) => disabled(said(&error)),
    }
}
