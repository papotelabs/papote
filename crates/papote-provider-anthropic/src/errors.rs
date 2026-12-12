//! Maps the API's HTTP statuses and error bodies to [`ProviderError`] kinds.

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
    let lower = message.to_lowercase();
    let kind = match (status, kind_text) {
        (Some(401 | 403), _) | (_, "authentication_error" | "permission_error") => {
            ProviderErrorKind::Authentication
        }
        (Some(429), _) | (_, "rate_limit_error") => ProviderErrorKind::RateLimit,
        (Some(500..=599), _) | (_, "overloaded_error" | "api_error") => {
            ProviderErrorKind::Unavailable
        }
        _ if lower.contains("prompt is too long") || lower.contains("context window") => {
            ProviderErrorKind::ContextFull
        }
        _ => ProviderErrorKind::Other,
    };
    ProviderError::new(kind, message)
}

/// Whether a status is worth retrying before the stream starts (overloaded, server errors).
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

    #[test]
    fn statuses_and_types_map_to_kinds() {
        let e = |s, t: &str, m: &str| {
            error_from_body(
                s,
                &json!({ "type": "error", "error": { "type": t, "message": m } }),
            )
            .kind
        };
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
    fn scrub_hides_the_key() {
        assert_eq!(
            scrub("key sk-ant-123 refused", Some("sk-ant-123")),
            "key [redacted] refused"
        );
        assert_eq!(scrub("nothing", None), "nothing");
    }
}
