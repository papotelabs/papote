//! What an exported conversation leaves out of its text: secret-looking values and
//! token-shaped strings, and the middle of very long tool results. Pure string work.

use serde_json::Value;

/// What stands where a value was left out.
pub const REDACTED: &str = "[redacted]";

/// Longest tool result kept whole, in characters. A longer one keeps its first
/// [`RESULT_HEAD`] and last [`RESULT_TAIL`] characters around a marker: the start says what
/// ran, the end how it finished (a compiler's error, a test summary).
pub const RESULT_MAX_CHARS: usize = 10_000;
/// Characters kept from the start of a cut result.
const RESULT_HEAD: usize = 8_000;
/// Characters kept from the end of a cut result.
const RESULT_TAIL: usize = 2_000;

/// Key names (lower case, without `_` and `-`) whose value is left out wherever they appear.
const SECRET_KEYS: [&str; 7] = [
    "authorization",
    "cookie",
    "setcookie",
    "credentials",
    "passphrase",
    "passwd",
    "sessionid",
];

/// Key-name endings (same normalisation) whose value is left out: `githubToken`,
/// `ANTHROPIC_API_KEY`, `dbPassword`, `clientSecret`, `aws_secret_access_key`.
const SECRET_KEY_ENDS: [&str; 6] = [
    "token",
    "apikey",
    "password",
    "secret",
    "accesskey",
    "privatekey",
];

/// Keys holding environment variables: their names are kept, their values left out.
const ENV_KEYS: [&str; 3] = ["env", "environment", "envvars"];

/// Token prefixes of well-known services; one followed by a long run of token characters
/// holding a digit is taken for a key.
const TOKEN_PREFIXES: [&str; 17] = [
    "sk-ant-",
    "sk-proj-",
    "sk-",
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "AKIA",
    "AIza",
    "hf_",
    "npm_",
];

/// Shortest body after a prefix that is taken for a key.
const TOKEN_MIN_BODY: usize = 16;

/// `value` with every secret-looking entry left out, recursively: the values of secret
/// keys, the values of environment maps (names kept), and token-shaped text in every string.
/// A `secret:<plugin>/<id>` reference is a name, not a value, and is kept.
pub fn redact_value(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(scrub_text(s)),
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, v)| (key.clone(), redact_entry(key, v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The value of `key` in an object, as [`redact_value`] leaves it.
fn redact_entry(key: &str, value: &Value) -> Value {
    let norm = normalise(key);
    if ENV_KEYS.contains(&norm.as_str()) {
        return redact_env(value);
    }
    let reference = value.as_str().is_some_and(|s| s.starts_with("secret:"));
    if is_secret_key(&norm) && !value.is_null() && !reference {
        return Value::String(REDACTED.to_owned());
    }
    redact_value(value)
}

/// An environment: a map's names kept and values left out; `NAME=value` items cut after `=`.
fn redact_env(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.keys()
                .map(|k| (k.clone(), Value::String(REDACTED.to_owned())))
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| match item.as_str().and_then(|s| s.split_once('=')) {
                    Some((name, _)) => Value::String(format!("{name}={REDACTED}")),
                    None => redact_value(item),
                })
                .collect(),
        ),
        Value::Null => Value::Null,
        _ => Value::String(REDACTED.to_owned()),
    }
}

fn normalise(key: &str) -> String {
    key.chars()
        .filter(|c| *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_secret_key(norm: &str) -> bool {
    SECRET_KEYS.contains(&norm) || SECRET_KEY_ENDS.iter().any(|end| norm.ends_with(end))
}

/// `text` with every token-shaped run (a known service prefix, `Bearer …`, a JWT) replaced
/// by [`REDACTED`].
pub fn scrub_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut at_boundary = true;
    while let Some(c) = rest.chars().next() {
        if at_boundary && let Some((kept, len)) = token_at(rest) {
            out.push_str(&rest[..kept]);
            out.push_str(REDACTED);
            rest = &rest[len..];
            at_boundary = false;
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
        at_boundary = !c.is_ascii_alphanumeric();
    }
    out
}

/// The token starting `s`, when one does: how many bytes of it to keep (`Bearer `, so a
/// reader still sees what kind of header it was) and its whole length, both in bytes.
fn token_at(s: &str) -> Option<(usize, usize)> {
    if let Some(prefix) = TOKEN_PREFIXES.iter().find(|p| s.starts_with(**p)) {
        let body = run_len(&s[prefix.len()..], is_token_char);
        let digit = s[prefix.len()..prefix.len() + body]
            .chars()
            .any(|c| c.is_ascii_digit());
        return (body >= TOKEN_MIN_BODY && digit).then_some((0, prefix.len() + body));
    }
    const BEARER: &str = "bearer ";
    if s.get(..BEARER.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(BEARER))
    {
        let body = run_len(&s[BEARER.len()..], is_bearer_char);
        return (body >= TOKEN_MIN_BODY).then_some((BEARER.len(), BEARER.len() + body));
    }
    if s.starts_with("eyJ") {
        let body = run_len(s, is_bearer_char);
        let dots = s[..body].matches('.').count();
        return (body >= 3 * TOKEN_MIN_BODY && dots >= 2).then_some((0, body));
    }
    None
}

fn run_len(s: &str, keep: fn(char) -> bool) -> usize {
    s.char_indices()
        .find(|(_, c)| !keep(*c))
        .map_or(s.len(), |(i, _)| i)
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn is_bearer_char(c: char) -> bool {
    is_token_char(c) || matches!(c, '.' | '+' | '/' | '=' | '~')
}

/// `text` cut to [`RESULT_MAX_CHARS`]: its start and end kept around a marker saying how
/// many characters were left out. Shorter text is returned as is.
pub fn truncate_result(text: &str) -> String {
    let total = text.chars().count();
    if total <= RESULT_MAX_CHARS {
        return text.to_owned();
    }
    let cut = total - RESULT_HEAD - RESULT_TAIL;
    let head: String = text.chars().take(RESULT_HEAD).collect();
    let tail: String = text.chars().skip(total - RESULT_TAIL).collect();
    format!("{head}\n[… {cut} characters cut by the export …]\n{tail}")
}
