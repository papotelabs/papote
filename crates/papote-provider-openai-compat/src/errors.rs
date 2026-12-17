//! Maps the API's HTTP statuses and error bodies to [`ProviderError`] kinds, as the Anthropic
//! provider does. OpenAI answers `{"error": {message, type, code, param}}`; compatible servers
//! vary (`{"error": "text"}`, `{"message": …}`, `{"detail": …}`), so each place is tried.

use papote_core::provider::{ProviderError, ProviderErrorKind};
use serde_json::Value;

/// The longest error message kept: a server may answer with a page of HTML or a stack trace.
const MAX_MESSAGE_CHARS: usize = 2000;

/// An error from a status (if any) and a body (an error response, or an `error` frame of the
/// stream).
pub fn error_from_body(status: Option<u16>, body: &Value) -> ProviderError {
    let text_at = |pointer: &str| body.pointer(pointer).and_then(Value::as_str);
    let kind_text = text_at("/error/type").or_else(|| text_at("/type"));
    let code = text_at("/error/code").or_else(|| text_at("/code"));
    let message = text_at("/error/message")
        .or_else(|| text_at("/error"))
        .or_else(|| text_at("/message"))
        .or_else(|| text_at("/detail"))
        .filter(|m| !m.trim().is_empty())
        .map(|m| m.chars().take(MAX_MESSAGE_CHARS).collect::<String>())
        .unwrap_or_else(|| match status {
            Some(s) => format!("HTTP {s}"),
            None => "unknown error".to_owned(),
        });
    let lower = message.to_lowercase();
    let says = |words: &[&str]| {
        words
            .iter()
            .any(|w| kind_text == Some(*w) || code == Some(*w))
    };
    let kind = if says(&["insufficient_quota", "billing_hard_limit_reached"]) {
        // A 429 that no wait cures: the account is out of credit.
        ProviderErrorKind::Other
    } else if matches!(status, Some(401 | 403))
        || says(&[
            "authentication_error",
            "permission_error",
            "invalid_api_key",
            "permission_denied",
        ])
    {
        ProviderErrorKind::Authentication
    } else if status == Some(429) || says(&["rate_limit_exceeded", "rate_limit_error", "tokens"]) {
        ProviderErrorKind::RateLimit
    } else if matches!(status, Some(500..=599))
        || says(&[
            "server_error",
            "overloaded_error",
            "api_error",
            "service_unavailable",
        ])
    {
        ProviderErrorKind::Unavailable
    } else if says(&["context_length_exceeded", "string_above_max_length"])
        || lower.contains("context length")
        || lower.contains("context window")
        || lower.contains("maximum context")
        || lower.contains("prompt is too long")
    {
        ProviderErrorKind::ContextFull
    } else {
        ProviderErrorKind::Other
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

    fn kind(status: Option<u16>, body: Value) -> ProviderErrorKind {
        error_from_body(status, &body).kind
    }

    #[test]
    fn statuses_types_and_codes_map_to_kinds() {
        let openai = |t: &str, c: &str, m: &str| json!({ "error": { "type": t, "code": c, "message": m, "param": null } });
        assert_eq!(
            kind(
                Some(401),
                openai("invalid_request_error", "invalid_api_key", "bad key")
            ),
            ProviderErrorKind::Authentication
        );
        assert_eq!(
            kind(Some(429), openai("requests", "rate_limit_exceeded", "slow")),
            ProviderErrorKind::RateLimit
        );
        assert_eq!(
            kind(
                Some(429),
                openai("insufficient_quota", "insufficient_quota", "no credit")
            ),
            ProviderErrorKind::Other,
            "a wait does not cure an empty account"
        );
        assert_eq!(
            kind(Some(503), openai("server_error", "", "busy")),
            ProviderErrorKind::Unavailable
        );
        assert_eq!(
            kind(
                Some(400),
                openai(
                    "invalid_request_error",
                    "context_length_exceeded",
                    "This model's maximum context length is 400000 tokens."
                )
            ),
            ProviderErrorKind::ContextFull
        );
        assert_eq!(
            kind(Some(400), openai("invalid_request_error", "", "bad field")),
            ProviderErrorKind::Other
        );
        // A mid-stream error frame has no status: its type says the kind.
        assert_eq!(
            kind(None, openai("server_error", "", "oops")),
            ProviderErrorKind::Unavailable
        );
    }

    #[test]
    fn other_servers_shapes_give_their_message() {
        let message = |b: Value| error_from_body(Some(400), &b).message;
        assert_eq!(
            message(json!({ "error": "model not found" })),
            "model not found"
        );
        assert_eq!(
            message(
                json!({ "object": "error", "message": "Invalid model", "type": "invalid_model" })
            ),
            "Invalid model"
        );
        assert_eq!(message(json!({ "detail": "Not Found" })), "Not Found");
        assert_eq!(message(json!("x")), "HTTP 400");
        assert_eq!(message(json!({ "error": { "message": "  " } })), "HTTP 400");
        let long = "x".repeat(10_000);
        assert_eq!(message(json!({ "error": long })).len(), MAX_MESSAGE_CHARS);
    }

    #[test]
    fn scrub_hides_the_key() {
        assert_eq!(
            scrub("key sk-proj-123 refused", Some("sk-proj-123")),
            "key [redacted] refused"
        );
        assert_eq!(scrub("nothing", None), "nothing");
        assert_eq!(scrub("nothing", Some("")), "nothing");
    }
}
