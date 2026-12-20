//! Maps HTTP statuses and error bodies to [`ProviderError`] kinds.
//!
//! Services word their errors differently: `{"error": {"message", "type", "code"}}` (the
//! OpenAI shape), `{"message", "type", "code"}` at the top, or `{"detail": "..."}`. Each is
//! read; the status decides the kind first, the type or code and the message after.

use papote_core::provider::{ProviderError, ProviderErrorKind};
use serde_json::Value;

/// The error's object: `error` when it is one, else the body itself.
fn error_object(body: &Value) -> &Value {
    match body.get("error") {
        Some(e) if e.is_object() => e,
        _ => body,
    }
}

/// A field of the error as text: a string as is, a number as its digits.
fn text_of(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// The error's message: `error.message`, `message`, `error` as a string, or `detail` (a string,
/// or a list of `{msg}`); `HTTP <status>` when there is none.
fn message_of(body: &Value, status: Option<u16>) -> String {
    let object = error_object(body);
    text_of(object, "message")
        .or_else(|| body.get("error").and_then(Value::as_str).map(str::to_owned))
        .or_else(|| text_of(body, "detail"))
        .or_else(|| {
            let items = body.get("detail")?.as_array()?;
            let words: Vec<&str> = items
                .iter()
                .filter_map(|i| i.get("msg").and_then(Value::as_str))
                .collect();
            (!words.is_empty()).then(|| words.join("; "))
        })
        .unwrap_or_else(|| match status {
            Some(s) => format!("HTTP {s}"),
            None => "unknown error".to_owned(),
        })
}

/// Whether the words say the request does not fit the model's context window.
fn context_full(code: &str, lower: &str) -> bool {
    code == "context_length_exceeded"
        || [
            "context length",
            "context window",
            "maximum context",
            "prompt is too long",
            "too many tokens",
        ]
        .iter()
        .any(|w| lower.contains(w))
}

/// An error from a status (if any: `None` for an error sent inside the stream) and a body.
pub fn error_from_body(status: Option<u16>, body: &Value) -> ProviderError {
    let object = error_object(body);
    let kind_text = text_of(object, "type").unwrap_or_default();
    let code = text_of(object, "code").unwrap_or_default();
    let message = message_of(body, status);
    let lower = message.to_lowercase();
    // A spent quota is not lifted by waiting: it is said as is, not as a rate limit.
    let quota = code == "insufficient_quota" || kind_text == "insufficient_quota";
    let kind = match (status, kind_text.as_str()) {
        (Some(401 | 403), _) | (_, "authentication_error" | "permission_error") => {
            ProviderErrorKind::Authentication
        }
        _ if quota => ProviderErrorKind::Other,
        (Some(429), _) | (_, "rate_limit_error" | "rate_limit_exceeded") => {
            ProviderErrorKind::RateLimit
        }
        (Some(500..=599), _) | (_, "server_error" | "overloaded_error" | "api_error") => {
            ProviderErrorKind::Unavailable
        }
        _ if context_full(&code, &lower) => ProviderErrorKind::ContextFull,
        _ => ProviderErrorKind::Other,
    };
    ProviderError::new(kind, message)
}

/// Whether a status is worth retrying before the stream starts (server errors).
pub fn retryable(status: u16) -> bool {
    matches!(status, 500 | 502 | 503 | 504 | 529)
}

/// Removes the key from text that may echo it (error bodies, transport errors).
pub fn scrub(text: &str, key: Option<&str>) -> String {
    match key {
        Some(k) if !k.is_empty() => text.replace(k, "[redacted]"),
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn kind(status: Option<u16>, body: Value) -> ProviderErrorKind {
        error_from_body(status, &body).kind
    }

    #[test]
    fn statuses_types_and_codes_map_to_kinds() {
        use ProviderErrorKind::*;
        let openai =
            |t: &str, c: &str, m: &str| json!({"error": {"type": t, "code": c, "message": m}});
        assert_eq!(kind(Some(401), json!({})), Authentication);
        assert_eq!(kind(Some(403), json!("x")), Authentication);
        assert_eq!(
            kind(Some(429), openai("requests", "rate_limit_exceeded", "slow")),
            RateLimit
        );
        assert_eq!(
            kind(
                Some(429),
                openai("insufficient_quota", "insufficient_quota", "pay")
            ),
            Other
        );
        assert_eq!(kind(Some(503), json!({"detail": "busy"})), Unavailable);
        assert_eq!(kind(None, openai("server_error", "", "oops")), Unavailable);
        assert_eq!(
            kind(
                Some(400),
                openai("invalid_request_error", "context_length_exceeded", "long")
            ),
            ContextFull
        );
        assert_eq!(
            kind(
                Some(400),
                json!({"object": "error", "message": "Prompt contains 200000 tokens, too many tokens for model", "type": "invalid_request_error", "code": 3051})
            ),
            ContextFull
        );
        assert_eq!(
            kind(Some(400), openai("invalid_request_error", "", "bad field")),
            Other
        );
    }

    #[test]
    fn the_message_is_found_in_each_shape() {
        let m = |body: Value| error_from_body(Some(400), &body).message;
        assert_eq!(m(json!({"error": {"message": "a"}})), "a");
        assert_eq!(m(json!({"message": "b", "type": "x"})), "b");
        assert_eq!(m(json!({"error": "c"})), "c");
        assert_eq!(m(json!({"detail": "d"})), "d");
        assert_eq!(m(json!({"detail": [{"msg": "e"}, {"msg": "f"}]})), "e; f");
        assert_eq!(m(json!(null)), "HTTP 400");
        assert_eq!(error_from_body(None, &json!({})).message, "unknown error");
    }

    #[test]
    fn scrub_hides_the_key() {
        assert_eq!(
            scrub("key sk-123 refused", Some("sk-123")),
            "key [redacted] refused"
        );
        assert_eq!(scrub("nothing", None), "nothing");
        assert_eq!(scrub("nothing", Some("")), "nothing");
    }
}
