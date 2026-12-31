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

/// Whether the error says the request does not fit the model's context window: the code
/// `context_length_exceeded` first, else the words, which services have no code for, read
/// only for a failure of the request itself (a `400`, `413` or `422`, or an error sent inside
/// the stream, which has no status), never to reclassify a failure the status already names.
fn context_full(status: Option<u16>, code: &str, lower: &str) -> bool {
    if code == "context_length_exceeded" {
        return true;
    }
    matches!(status, None | Some(400 | 413 | 422))
        && [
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
        _ if context_full(status, &code, &lower) => ProviderErrorKind::ContextFull,
        _ => ProviderErrorKind::Other,
    };
    // An authentication error's own words may echo part of the key: never kept.
    let message = if kind == ProviderErrorKind::Authentication {
        if status == Some(403) || kind_text == "permission_error" {
            "Forbidden".to_owned()
        } else {
            "Unauthorized".to_owned()
        }
    } else {
        message
    };
    ProviderError::new(kind, message)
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
    fn the_words_never_override_a_status_that_names_the_failure() {
        use ProviderErrorKind::*;
        let words = json!({"error": {"message": "the context window is full"}});
        assert_eq!(kind(Some(404), words.clone()), Other);
        assert_eq!(kind(Some(503), words.clone()), Unavailable);
        assert_eq!(kind(Some(429), words.clone()), RateLimit);
        assert_eq!(kind(Some(400), words.clone()), ContextFull);
        assert_eq!(kind(Some(413), words.clone()), ContextFull);
        assert_eq!(kind(None, words), ContextFull, "an error inside the stream");
        // The code is a field, not a guess: it holds whatever the status.
        let coded = json!({"error": {"code": "context_length_exceeded", "message": "x"}});
        assert_eq!(kind(Some(404), coded), ContextFull);
    }

    /// A made-up key, built at runtime, and its masked form as OpenAI echoes it.
    fn made_up_key() -> (String, String) {
        let key = ["oai", "QA", "not", "a", "real", "key", "0000"].join("-");
        let masked = format!("{}**********{}", &key[..8], &key[key.len() - 4..]);
        (key, masked)
    }

    /// Whether `text` holds the key or any run of 5 or more of its characters.
    fn leaks(text: &str, key: &str) -> bool {
        key.as_bytes()
            .windows(5)
            .any(|w| text.contains(std::str::from_utf8(w).unwrap()))
    }

    fn assert_no_leak(err: &ProviderError, key: &str, masked: &str) {
        for text in [err.message.clone(), err.to_string()] {
            assert!(!leaks(&text, key), "a run of the key is in the error");
            assert!(!text.contains(&masked[..8]), "the masked prefix is kept");
            assert!(
                !text.contains(&masked[masked.len() - 4..]),
                "the masked suffix is kept"
            );
        }
    }

    #[test]
    fn a_refused_key_is_said_as_unauthorized_without_any_part_of_the_key() {
        let (key, masked) = made_up_key();
        let body = json!({"error": {
            "message": format!("Incorrect API key provided: {masked}. You can find your API key at https://platform.openai.com/account/api-keys."),
            "type": "invalid_request_error",
            "code": "invalid_api_key"
        }});
        let err = error_from_body(Some(401), &body);
        assert_eq!(err.kind, ProviderErrorKind::Authentication);
        assert_eq!(err.message, "Unauthorized");
        assert_no_leak(&err, &key, &masked);
        // The whole key, echoed in full, goes the same way.
        let whole = json!({"error": {"message": format!("bad key {key}")}});
        let err = error_from_body(Some(401), &whole);
        assert_eq!(err.message, "Unauthorized");
        assert_no_leak(&err, &key, &masked);
    }

    #[test]
    fn a_forbidden_key_is_said_as_forbidden_without_any_part_of_the_key() {
        let (key, masked) = made_up_key();
        let words = format!("Key {masked} may not do this ({key})");
        let by_status = json!({"error": {"message": words, "type": "invalid_request_error"}});
        let err = error_from_body(Some(403), &by_status);
        assert_eq!(err.kind, ProviderErrorKind::Authentication);
        assert_eq!(err.message, "Forbidden");
        assert_no_leak(&err, &key, &masked);
        let by_type = json!({"error": {"message": words, "type": "permission_error"}});
        let err = error_from_body(None, &by_type);
        assert_eq!(err.kind, ProviderErrorKind::Authentication);
        assert_eq!(err.message, "Forbidden");
        assert_no_leak(&err, &key, &masked);
    }
}
