//! The OpenAI provider's row, as the core would answer it, kept to what the views draw.
//!
//! Papote's `providers.list` holds one row per provider (`ProviderStatus` in `bindings/`): its
//! state, a line of detail, its models, why it is not usable, and where its API key comes from
//! (the variable's name, whether it is set, whether one is saved; never the key). The runner's
//! `providers.status { "id": "openai", "refresh"?: bool }` answers `{ "provider": row | null }`.
//! Only the fields below pass, so nothing else the row may hold one day reaches a view.

use serde_json::{Map, Value, json};

/// The provider's id in Papote.
pub const PROVIDER_ID: &str = "openai";
/// The most models kept.
pub const MAX_MODELS: usize = 200;
/// The most characters of a text kept.
const MAX_TEXT: usize = 300;

/// The answer's `provider`: `null` when this Papote has no OpenAI provider, else its row cut to
/// `{ id, label, state, detail, problem, models: [{ id, label }], key: { variable, variableSet,
/// saved } | null }`.
pub fn parse(answer: &str) -> Result<Value, String> {
    let answer: Value =
        serde_json::from_str(answer).map_err(|e| format!("Papote answered no JSON ({e})"))?;
    let row = answer
        .get("provider")
        .ok_or("Papote's answer has no provider field")?;
    if row.is_null() {
        return Ok(Value::Null);
    }
    let row = row
        .as_object()
        .ok_or("Papote's provider is not an object")?;
    let id = text(row, "id").unwrap_or_else(|| PROVIDER_ID.to_owned());
    if id != PROVIDER_ID {
        return Err(format!(
            "Papote answered the provider {id}, not {PROVIDER_ID}"
        ));
    }
    let state = text(row, "state").ok_or("Papote's provider has no state")?;
    Ok(json!({
        "id": id,
        "label": text(row, "label").unwrap_or_else(|| "OpenAI".to_owned()),
        "state": state,
        "detail": text(row, "detail").unwrap_or_default(),
        "problem": text(row, "problem"),
        "models": models(row.get("models")),
        "key": key(row.get("key")),
    }))
}

fn models(list: Option<&Value>) -> Vec<Value> {
    list.and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|m| {
            let m = m.as_object()?;
            let id = text(m, "id").filter(|i| !i.trim().is_empty())?;
            let label = text(m, "label").filter(|l| !l.trim().is_empty());
            Some(json!({ "label": label.unwrap_or_else(|| id.clone()), "id": id }))
        })
        .take(MAX_MODELS)
        .collect()
}

/// Where the key comes from; `null` when the row says nothing of a key.
fn key(key: Option<&Value>) -> Value {
    let Some(key) = key.and_then(Value::as_object) else {
        return Value::Null;
    };
    let saved = key.get("saved").and_then(Value::as_bool);
    json!({
        "variable": text(key, "variable").unwrap_or_else(|| "OPENAI_API_KEY".to_owned()),
        "variableSet": key.get("variableSet").and_then(Value::as_bool).unwrap_or(false),
        "saved": saved,
    })
}

fn text(v: &Map<String, Value>, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(|s| cut(s, MAX_TEXT))
}

/// At most `max` characters, an ellipsis after when cut.
pub fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_owned(),
    }
}
