//! The rate limits the Anthropic API reports in a response's headers
//! (`anthropic-ratelimit-<kind>-limit`, `-remaining`, `-reset`), for the kinds `requests`,
//! `tokens`, `input-tokens` and `output-tokens`. A kind the response says nothing of is left out;
//! a value that is not a number (or, for `reset`, not text) is `null`.

use serde_json::{Value, json};

/// The kinds read, in the order the views draw them.
pub const KINDS: [&str; 4] = ["requests", "tokens", "input-tokens", "output-tokens"];

const PREFIX: &str = "anthropic-ratelimit-";

/// `[{ kind, limit, remaining, reset }]`: `limit` and `remaining` whole numbers or `null`,
/// `reset` the RFC 3339 time the API gave or `null`. `headers` as received, any case.
pub fn parse(headers: &[(String, String)]) -> Vec<Value> {
    let find = |name: String| {
        headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(&name))
            .map(|(_, v)| v.trim())
    };
    KINDS
        .iter()
        .filter_map(|kind| {
            let limit = find(format!("{PREFIX}{kind}-limit"));
            let remaining = find(format!("{PREFIX}{kind}-remaining"));
            let reset = find(format!("{PREFIX}{kind}-reset"));
            if limit.is_none() && remaining.is_none() && reset.is_none() {
                return None;
            }
            let number = |v: Option<&str>| v.and_then(|t| t.parse::<u64>().ok());
            Some(json!({
                "kind": kind,
                "limit": number(limit),
                "remaining": number(remaining),
                "reset": reset.filter(|t| !t.is_empty() && t.len() <= 64),
            }))
        })
        .collect()
}
