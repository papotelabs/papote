//! One read of the Anthropic API. Where the provider finds its key comes from the core's
//! `anthropic.status` ([`Found`]); only a key saved in Papote's secret store can be sent, so the
//! request (`GET /v1/models` with the key as a secret reference) is made only then. Its outcome
//! says whether the API accepted the key, its answer gives the models and, in its headers, the
//! rate limits.
//!
//! A key that comes only from `ANTHROPIC_API_KEY` is the provider's to use: the runner resolves
//! `secret:anthropic/apiKey` from the secret store alone, so the plugin says the key is there and
//! where, and that the models and limits need it saved in Papote.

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

/// Where the provider finds its key, as the core's `anthropic.status` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// Saved in Papote's secret store (which wins over the environment).
    Stored,
    /// `ANTHROPIC_API_KEY` in Papote's environment, none saved.
    Env,
    /// The secret store is locked and the variable unset.
    Locked,
    /// Neither.
    Missing,
    /// The core could not say (it is stopping, or answered something else).
    Unknown,
}

impl Found {
    /// The word of `apiKey` in `api.read`'s answer.
    pub fn word(self) -> &'static str {
        match self {
            Found::Stored => "stored",
            Found::Env => "env",
            Found::Locked => "locked",
            Found::Missing => "missing",
            Found::Unknown => "unknown",
        }
    }

    /// Whether the reference is worth sending: a key is saved, or the core could not say.
    pub fn sendable(self) -> bool {
        matches!(self, Found::Stored | Found::Unknown)
    }

    /// The provider's state when no request was answered.
    fn state(self) -> &'static str {
        match self {
            Found::Env => "environment",
            Found::Locked => "locked",
            Found::Stored => "unknown",
            Found::Missing | Found::Unknown => "notConfigured",
        }
    }
}

/// The core's `anthropic.status` answer, `{ "apiKey": … }`, as a [`Found`]: `Unknown` for a
/// refusal or another shape, logged.
pub fn found(status: Result<String, String>) -> Found {
    let text = match status {
        Ok(text) => text,
        Err(why) => {
            eprintln!("anthropic: anthropic.status refused: {why}");
            return Found::Unknown;
        }
    };
    let said = serde_json::from_str::<Value>(&text).ok();
    match said.as_ref().and_then(|v| v["apiKey"].as_str()) {
        Some("stored") => Found::Stored,
        Some("env") => Found::Env,
        Some("locked") => Found::Locked,
        Some("missing") => Found::Missing,
        _ => {
            eprintln!("anthropic: anthropic.status answered another shape");
            Found::Unknown
        }
    }
}

/// What a refused request says of the key, when it is the reference that was refused: the
/// runner's words for a secret with no value, or a locked store (`SecretRefusal` in the core).
/// `None`: another failure (the network, the sandbox), which is the caller's error.
pub fn refused_key(why: &str) -> Option<Found> {
    if why.contains("has no value") {
        Some(Found::Missing)
    } else if why.contains("secret store is locked") {
        Some(Found::Locked)
    } else {
        None
    }
}

/// The answer of `api.read` when no request was answered: the key's place `found`, and the state
/// that `why` gives (`found` itself, or the reference's refusal).
pub fn unsent(found: Found, why: Found, now: u64) -> Value {
    json!({
        "apiKey": found.word(),
        "state": why.state(),
        "httpStatus": null,
        "problem": null,
        "models": null,
        "modelsMore": false,
        "limits": [],
        "readAt": now,
    })
}

/// The answer of `api.read` from the API's reply to the key saved in Papote.
pub fn answer(reply: &Reply, now: u64) -> Value {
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
        "apiKey": Found::Stored.word(),
        "state": state,
        "httpStatus": reply.status,
        "problem": problem,
        "models": models,
        "modelsMore": more,
        "limits": rate_limits::parse(&reply.headers),
        "readAt": now,
    })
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
    // A refused key: a fixed word, never the body, which may echo part of the key.
    match reply.status {
        401 => return "Unauthorized".to_owned(),
        403 => return "Forbidden".to_owned(),
        _ => {}
    }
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
