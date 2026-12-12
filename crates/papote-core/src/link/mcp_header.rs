//! The `x-mcp-header` annotation of a modern-era tool (wiki: External MCP servers › Modern
//! requests; MCP 2026-07-28, Streamable HTTP › Custom Headers from Tool Parameters): a
//! parameter the server wants mirrored into an `Mcp-Param-<name>` header of every call.
//!
//! The spec makes a client refuse a tool whose annotation breaks its rules (the tool is left
//! out of the list, [`super::tool_list::ToolListing`]) and mirror the value of each valid one
//! on a call. Both are pure and live here; the header's encoding on the wire is the adapter's.

use serde_json::Value;

/// The schema keyword that marks a parameter.
const KEYWORD: &str = "x-mcp-header";
/// Keywords whose value is data, not a schema: never searched for annotations.
const DATA_KEYWORDS: [&str; 4] = ["default", "examples", "const", "enum"];
/// The largest integer JavaScript holds exactly, the spec's bound for a mirrored integer.
const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// One parameter a call mirrors into a header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderParam {
    /// The chain of `properties` keys from the schema's root to the parameter.
    pub path: Vec<String>,
    /// The annotation's value: the header is `Mcp-Param-<name>`. An HTTP token, so a valid
    /// header name once prefixed.
    pub name: String,
}

/// The parameters `schema` (a tool's `inputSchema`) mirrors into headers, or why the tool is
/// to be refused: an annotation that is empty or not an HTTP token, on a type other than
/// integer, string or boolean, not reachable from the root through `properties` alone, or
/// used twice (names compared without case).
pub fn header_params(schema: &Value) -> Result<Vec<HeaderParam>, String> {
    let mut found = Vec::new();
    walk(schema, &mut Vec::new(), true, &mut found)?;
    for (i, param) in found.iter().enumerate() {
        if found[..i]
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&param.name))
        {
            return Err(format!("its x-mcp-header {:?} is used twice", param.name));
        }
    }
    Ok(found)
}

/// `node`, a schema at `path`, and every schema within it. `reachable` holds while every step
/// from the root was a `properties` key.
fn walk(
    node: &Value,
    path: &mut Vec<String>,
    reachable: bool,
    found: &mut Vec<HeaderParam>,
) -> Result<(), String> {
    match node {
        Value::Array(items) => {
            for item in items {
                walk(item, path, false, found)?;
            }
            Ok(())
        }
        Value::Object(map) => {
            if let Some(name) = map.get(KEYWORD) {
                found.push(annotation(node, name, path, reachable)?);
            }
            for (key, value) in map {
                walk_member(key, value, path, reachable, found)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// One keyword of a schema object: `properties` is walked by name, a schema keyword as a
/// non-reachable subschema, the annotation and data keywords not at all.
fn walk_member(
    key: &str,
    value: &Value,
    path: &mut Vec<String>,
    reachable: bool,
    found: &mut Vec<HeaderParam>,
) -> Result<(), String> {
    if key == "properties" {
        match value.as_object() {
            Some(properties) => walk_properties(properties, path, reachable, found),
            None => Ok(()),
        }
    } else if key != KEYWORD && !DATA_KEYWORDS.contains(&key) {
        walk(value, path, false, found)
    } else {
        Ok(())
    }
}

/// Every schema of a `properties` object, each under its property name.
fn walk_properties(
    properties: &serde_json::Map<String, Value>,
    path: &mut Vec<String>,
    reachable: bool,
    found: &mut Vec<HeaderParam>,
) -> Result<(), String> {
    for (property, schema) in properties {
        path.push(property.clone());
        walk(schema, path, reachable, found)?;
        path.pop();
    }
    Ok(())
}

/// The annotation `name` on `schema` at `path`, checked.
fn annotation(
    schema: &Value,
    name: &Value,
    path: &[String],
    reachable: bool,
) -> Result<HeaderParam, String> {
    let Some(name) = name.as_str() else {
        return Err("an x-mcp-header is not a string".into());
    };
    if name.is_empty() {
        return Err("an x-mcp-header is empty".into());
    }
    if !name.bytes().all(is_tchar) {
        return Err(format!("its x-mcp-header {name:?} is not an HTTP token"));
    }
    if !reachable || path.is_empty() {
        return Err(format!(
            "its x-mcp-header {name:?} is on a schema not reachable through properties alone"
        ));
    }
    if !primitive(schema.get("type")) {
        return Err(format!(
            "its x-mcp-header {name:?} is on a parameter that is not an integer, string or \
             boolean"
        ));
    }
    Ok(HeaderParam {
        path: path.to_vec(),
        name: name.to_owned(),
    })
}

/// A `type` of integer, string or boolean, or a list of them that may add `null`.
fn primitive(kind: Option<&Value>) -> bool {
    let allowed = |t: &str| matches!(t, "integer" | "string" | "boolean");
    match kind {
        Some(Value::String(t)) => allowed(t),
        Some(Value::Array(types)) => {
            let names: Option<Vec<&str>> = types.iter().map(Value::as_str).collect();
            names.is_some_and(|names| {
                names.iter().all(|t| allowed(t) || *t == "null") && names.iter().any(|t| allowed(t))
            })
        }
        _ => false,
    }
}

/// RFC 9110's `tchar`.
fn is_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// The text a call's `arguments` give `param`'s header, before any encoding: a string as it
/// is, an integer in decimal, a boolean as `true` or `false`. `None` when the value is absent
/// or `null` (the header is left out); an error for a value that cannot be mirrored (an object,
/// a list, a fraction, an integer past JavaScript's safe range), so the call is not sent.
pub fn header_value(param: &HeaderParam, arguments: &Value) -> Result<Option<String>, String> {
    let mut value = arguments;
    for key in &param.path {
        match value.get(key) {
            Some(next) => value = next,
            None => return Ok(None),
        }
    }
    let cannot = || {
        Err(format!(
            "argument {} cannot be sent in header Mcp-Param-{}",
            param.path.join("."),
            param.name
        ))
    };
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        Value::Bool(b) => Ok(Some(b.to_string())),
        Value::Number(n) => match whole(n) {
            Some(i) if i.abs() <= MAX_SAFE_INTEGER => Ok(Some(i.to_string())),
            _ => cannot(),
        },
        _ => cannot(),
    }
}

/// `n` when it is a whole number an `i64` holds (`42.0` is `42`).
fn whole(n: &serde_json::Number) -> Option<i64> {
    if let Some(i) = n.as_i64() {
        return Some(i);
    }
    let f = n.as_f64()?;
    // Bounded by the safe range first, so the cast is exact.
    (f.fract() == 0.0 && f.abs() <= MAX_SAFE_INTEGER as f64).then_some(f as i64)
}

#[cfg(test)]
#[path = "mcp_header_tests.rs"]
mod tests;
