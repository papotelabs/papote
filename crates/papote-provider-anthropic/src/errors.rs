//! Maps the API's HTTP statuses and error bodies to [`ProviderError`] kinds: the status and the
//! error's `type` decide first, its words only where those leave it open.

use papote_core::provider::{ProviderError, ProviderErrorKind};
use serde_json::Value;

/// An error from a status (if any) and a body `{ "type": "error", "error": { type, message } }`.
pub fn error_from_body(status: Option<u16>, body: &Value) -> ProviderError {
    let kind_text = body
        .pointer("/error/type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let message = body
        .pointer("/error/message")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| match status {
            Some(s) => format!("HTTP {s}"),
            None => "unknown error".to_owned(),
        });
    let kind = match (status, kind_text) {
        (Some(401 | 403), _) | (_, "authentication_error" | "permission_error") => {
            ProviderErrorKind::Authentication
        }
        (Some(429), _) | (_, "rate_limit_error") => ProviderErrorKind::RateLimit,
        (Some(500..=599), _) | (_, "overloaded_error" | "api_error") => {
            ProviderErrorKind::Unavailable
        }
        (Some(413), _) | (_, "request_too_large") => ProviderErrorKind::ContextFull,
        // The API words an over-long prompt as an invalid request: the words are read only
        // when the status and type leave it open, never to reclassify another failure.
        (Some(400) | None, "" | "invalid_request_error") if says_context_full(&message) => {
            ProviderErrorKind::ContextFull
        }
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

/// Whether the words say the prompt does not fit the context window.
fn says_context_full(message: &str) -> bool {
    let lower = message.to_lowercase();
    ["prompt is too long", "context window", "context limit"]
        .iter()
        .any(|w| lower.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn kind_of(s: Option<u16>, t: &str, m: &str) -> ProviderErrorKind {
        error_from_body(
            s,
            &json!({ "type": "error", "error": { "type": t, "message": m } }),
        )
        .kind
    }

    #[test]
    fn statuses_and_types_map_to_kinds() {
        let e = kind_of;
        assert_eq!(
            e(Some(401), "authentication_error", "bad key"),
            ProviderErrorKind::Authentication
        );
        assert_eq!(
            e(Some(429), "rate_limit_error", "slow"),
            ProviderErrorKind::RateLimit
        );
        assert_eq!(
            e(Some(529), "overloaded_error", "busy"),
            ProviderErrorKind::Unavailable
        );
        assert_eq!(
            e(
                Some(400),
                "invalid_request_error",
                "prompt is too long: 1M tokens"
            ),
            ProviderErrorKind::ContextFull
        );
        assert_eq!(
            e(Some(400), "invalid_request_error", "bad field"),
            ProviderErrorKind::Other
        );
        assert_eq!(error_from_body(Some(502), &json!("x")).message, "HTTP 502");
    }

    #[test]
    fn a_request_too_large_is_a_full_context_by_its_status_or_type() {
        assert_eq!(
            kind_of(
                Some(413),
                "request_too_large",
                "Request exceeds the maximum size"
            ),
            ProviderErrorKind::ContextFull
        );
        assert_eq!(
            error_from_body(Some(413), &json!(null)).kind,
            ProviderErrorKind::ContextFull
        );
        assert_eq!(
            kind_of(None, "request_too_large", "too big"),
            ProviderErrorKind::ContextFull
        );
    }

    #[test]
    fn the_words_never_override_a_status_or_type_that_says_otherwise() {
        // A rate limit or a server error that mentions the context window stays what it is.
        let words = "prompt is too long for the context window";
        assert_eq!(
            kind_of(Some(429), "rate_limit_error", words),
            ProviderErrorKind::RateLimit
        );
        assert_eq!(
            kind_of(Some(503), "api_error", words),
            ProviderErrorKind::Unavailable
        );
        assert_eq!(
            kind_of(Some(404), "not_found_error", words),
            ProviderErrorKind::Other
        );
        // An error sent inside the stream has no status: its type decides, then its words.
        assert_eq!(
            kind_of(None, "invalid_request_error", words),
            ProviderErrorKind::ContextFull
        );
        assert_eq!(
            kind_of(None, "overloaded_error", words),
            ProviderErrorKind::Unavailable
        );
    }

    /// A made-up key, built at runtime, and its masked form as an API may echo it.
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
        let whole =
            json!({"error": {"type": "authentication_error", "message": format!("bad {key}")}});
        let err = error_from_body(None, &whole);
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
