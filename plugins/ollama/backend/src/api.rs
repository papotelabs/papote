//! Ollama's local HTTP API as this plugin reads it: `GET /api/version`, `GET /api/tags` (the
//! models on this computer) and `GET /api/ps` (the models loaded now). The answers are read in
//! `plugin.rs` over `wasi:http`; this module only turns their bodies into what the views draw,
//! keeping what a person reads and dropping the rest (digests, families, the parent model).

use serde_json::{Map, Value, json};

/// Where Ollama listens by default, and the one origin the plugin's grant names.
pub const BASE_URL: &str = "http://127.0.0.1:11434";
/// The server's version: `{ "version": "0.5.7" }`.
pub const VERSION_URL: &str = "http://127.0.0.1:11434/api/version";
/// The local models: `{ "models": [ { name, size, modified_at, details } ] }`.
pub const TAGS_URL: &str = "http://127.0.0.1:11434/api/tags";
/// The models loaded now: `{ "models": [ { name, size, size_vram, expires_at, details } ] }`.
pub const PS_URL: &str = "http://127.0.0.1:11434/api/ps";
/// The most of an answer read: a list of a few hundred models is far less.
pub const MAX_BODY: usize = 4 * 1024 * 1024;
/// The most models kept from one list.
pub const MAX_MODELS: usize = 500;
/// The most characters of a text field kept (a name, a quantization).
const MAX_TEXT: usize = 200;

/// `/api/version`'s version.
pub fn parse_version(body: &[u8]) -> Result<String, String> {
    let answer = json_object(body, "/api/version")?;
    text(&answer, "version").ok_or_else(|| "Ollama's /api/version answer has no version".into())
}

/// `/api/tags`, as `[{ name, size, modifiedAt, parameterSize, quantization, family, format }]`,
/// in Ollama's order (the most recently changed first). An entry with no name is left out.
pub fn parse_tags(body: &[u8]) -> Result<Vec<Value>, String> {
    let answer = json_object(body, "/api/tags")?;
    Ok(models(&answer, "/api/tags")?
        .iter()
        .filter_map(|m| {
            let name = name(m)?;
            let details = &m["details"];
            Some(json!({
                "name": name,
                "size": size(&m["size"]),
                "modifiedAt": text(m, "modified_at"),
                "parameterSize": text(details, "parameter_size"),
                "quantization": text(details, "quantization_level"),
                "family": text(details, "family"),
                "format": text(details, "format"),
            }))
        })
        .take(MAX_MODELS)
        .collect())
}

/// `/api/ps`, as `[{ name, size, sizeVram, expiresAt, contextLength, parameterSize, quantization }]`.
pub fn parse_ps(body: &[u8]) -> Result<Vec<Value>, String> {
    let answer = json_object(body, "/api/ps")?;
    Ok(models(&answer, "/api/ps")?
        .iter()
        .filter_map(|m| {
            let name = name(m)?;
            let details = &m["details"];
            Some(json!({
                "name": name,
                "size": size(&m["size"]),
                "sizeVram": size(&m["size_vram"]),
                "expiresAt": text(m, "expires_at"),
                "contextLength": m["context_length"].as_u64(),
                "parameterSize": text(details, "parameter_size"),
                "quantization": text(details, "quantization_level"),
            }))
        })
        .take(MAX_MODELS)
        .collect())
}

fn json_object(body: &[u8], path: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(format!("Ollama's {path} answer is not a JSON object")),
        Err(e) => Err(format!("Ollama's {path} answered no JSON ({e})")),
    }
}

/// The answer's `models`; `null` or missing is no model (an Ollama with none answers `[]`).
fn models<'a>(answer: &'a Map<String, Value>, path: &str) -> Result<&'a [Value], String> {
    match answer.get("models") {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(list)) => Ok(list),
        Some(_) => Err(format!(
            "Ollama's {path} answer has a models field that is not a list"
        )),
    }
}

/// A model's name: `name`, else `model` (both are the tag, `llama3.2:latest`).
fn name(m: &Value) -> Option<String> {
    text(m, "name")
        .or_else(|| text(m, "model"))
        .filter(|n| !n.trim().is_empty())
}

/// A size in bytes, or null when it is not a whole number of them.
fn size(v: &Value) -> Value {
    v.as_u64().map_or(Value::Null, Value::from)
}

fn text(v: &impl Index, key: &str) -> Option<String> {
    v.field(key)
        .and_then(Value::as_str)
        .map(|s| cut(s.trim(), MAX_TEXT))
        .filter(|s| !s.is_empty())
}

/// A JSON object or value read by key, so `text` takes both.
trait Index {
    fn field(&self, key: &str) -> Option<&Value>;
}

impl Index for Value {
    fn field(&self, key: &str) -> Option<&Value> {
        self.get(key)
    }
}

impl Index for Map<String, Value> {
    fn field(&self, key: &str) -> Option<&Value> {
        self.get(key)
    }
}

/// At most `max` characters, an ellipsis after when cut.
fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_owned(),
    }
}
