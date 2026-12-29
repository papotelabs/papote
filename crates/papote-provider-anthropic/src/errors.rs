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
}
