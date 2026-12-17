//! One read of the Anthropic API: `GET /v1/models` with the key as a secret reference. Its
//! outcome says where the key stands (saved in Papote or not, the store locked, accepted or
//! refused by the API), and its answer gives the models and, in its headers, the rate limits.
//!
//! What the plugin cannot see: `ANTHROPIC_API_KEY`. The provider reads it from Papote's own
//! environment, which a component never gets, so `environment` is always `"unknown"` here.

use crate::plugin::Reply;
use crate::rate_limits;
use serde_json::{Value, json};

/// The models list, the cheap request whose headers carry the rate limits.
pub const MODELS_URL: &str = "https://api.anthropic.com/v1/models?limit=100";
/// The API version the request names.
pub const API_VERSION: &str = "2023-06-01";
/// The key, by reference: the runner puts the value in the header, the plugin never holds it.
pub const KEY_REFERENCE: &str = "secret:anthropic/apiKey";
/// The most of the models list read.
pub const MAX_BODY: usize = 512 * 1024;
/// The most models kept.
const MAX_MODELS: usize = 200;
/// The most characters of the API's own error message kept.
const MAX_PROBLEM: usize = 300;

/// The request's headers.
pub fn headers() -> [(&'static str, &'static str); 3] {
    [
        ("x-api-key", KEY_REFERENCE),
        ("anthropic-version", API_VERSION),
        ("accept", "application/json"),
    ]
}

/// Where the key saved in Papote stands, as the runner's answer to the reference says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    /// A value was sent.
    Stored,
    /// The person has not saved one.
    Missing,
    /// The secret store is locked.
    Locked,
}

impl Secret {
    fn word(self) -> &'static str {
        match self {
            Secret::Stored => "stored",
            Secret::Missing => "missing",
            Secret::Locked => "locked",
        }
    }
}

/// What a refused request says of the key, when it is the reference that was refused: the
/// runner's words for a secret with no value, or a locked store (`SecretRefusal` in the core).
/// `None`: another failure (the network, the sandbox), which is the caller's error.
pub fn refused_key(why: &str) -> Option<Secret> {
    if why.contains("has no value") {
        Some(Secret::Missing)
    } else if why.contains("secret store is locked") {
        Some(Secret::Locked)
    } else {
        None
    }
}

/// The answer of `api.read`, from the request's outcome (`Err` only for a refused key).
pub fn answer(outcome: Result<&Reply, Secret>, now: u64) -> Value {
    let reply = match outcome {
        Err(secret) => {
            let state = if secret == Secret::Locked {
                "locked"
            } else {
                "notConfigured"
            };
            return json!({
                "key": key(secret),
                "state": state,
                "httpStatus": null,
                "problem": null,
                "models": null,
                "modelsMore": false,
                "limits": [],
                "readAt": now,
            });
        }
        Ok(reply) => reply,
    };
    let (state, models, more) = match reply.status {
        200 => {
            let (models, more) = models(&reply.body);
            ("configured", Some(models), more)
        }
        401 | 403 => ("rejected", None, false),
        // Rate limited: the key works, the limits below say which one is spent.
        429 => ("configured", None, false),
        _ => ("unknown", None, false),
    };
    let problem = (reply.status != 200).then(|| problem(reply));
    json!({
        "key": key(Secret::Stored),
        "state": state,
        "httpStatus": reply.status,
        "problem": problem,
        "models": models,
        "modelsMore": more,
        "limits": rate_limits::parse(&reply.headers),
        "readAt": now,
    })
}

fn key(secret: Secret) -> Value {
    json!({ "secret": secret.word(), "environment": "unknown" })
}

/// `[{ id, name, createdAt }]` and whether the API has more, from the models list's body.
pub fn models(body: &[u8]) -> (Vec<Value>, bool) {
    let Ok(list) = serde_json::from_slice::<Value>(body) else {
        return (Vec::new(), false);
    };
    let data = list["data"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let models: Vec<Value> = data
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str().filter(|i| !i.is_empty())?;
            let name = m["display_name"].as_str().unwrap_or(id);
            Some(json!({ "id": id, "name": name, "createdAt": m["created_at"].as_str() }))
        })
        .take(MAX_MODELS)
        .collect();
    let more = list["has_more"].as_bool().unwrap_or(false) || data.len() > MAX_MODELS;
    (models, more)
}

/// The API's own message for a refusal (`{ error: { message } }`), else its HTTP status.
fn problem(reply: &Reply) -> String {
    let said = serde_json::from_slice::<Value>(&reply.body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .filter(|m| !m.trim().is_empty());
    match said {
        Some(m) => cut(m.trim(), MAX_PROBLEM),
        None => format!("HTTP {}", reply.status),
    }
}

/// At most `max` characters, an ellipsis after when cut.
pub fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_owned(),
    }
}
