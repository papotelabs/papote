//! Ollama's failures as [`ProviderError`]s. It says them as `{"error": "<text>"}`, with an
//! HTTP status before the stream starts, or as a line of the stream (no status).

use papote_core::provider::{ProviderError, ProviderErrorKind};
use serde_json::Value;

/// The error's text: `error` as a string (Ollama's shape), else `error.message`; `HTTP
/// <status>` when there is none.
pub(crate) fn message_of(body: &Value, status: Option<u16>) -> String {
    let error = body.get("error");
    error
        .and_then(Value::as_str)
        .or_else(|| error?.get("message")?.as_str())
        .filter(|m| !m.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| match status {
            Some(s) => format!("HTTP {s}"),
            None => "unknown error".to_owned(),
        })
}

/// Whether `lower` (a message in lower case) says the request does not fit the context.
fn says_context_full(lower: &str) -> bool {
    [
        "context size",
        "context length",
        "context window",
        "maximum context",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

/// The error of a status (`None` inside the stream) and a body. The status decides the kind
/// first; the words make a refusal of the request itself (`400`, `413`, `422`, or a line of
/// the stream) `context full`.
pub(crate) fn from_body(status: Option<u16>, body: &Value) -> ProviderError {
    let message = message_of(body, status);
    let kind = match status {
        Some(401 | 403) => ProviderErrorKind::Authentication,
        Some(429) => ProviderErrorKind::RateLimit,
        Some(500..=599) => ProviderErrorKind::Unavailable,
        None | Some(400 | 413 | 422) if says_context_full(&message.to_lowercase()) => {
            ProviderErrorKind::ContextFull
        }
        _ => ProviderErrorKind::Other,
    };
    ProviderError::new(kind, message)
}

/// The two counts of Ollama's refusal of a prompt longer than the size it was given (asked
/// with `truncate: false`): `request (19908 tokens) exceeds the available context size (4096
/// tokens), try increasing it` → `(19908, 4096)`. `None` for any other text.
pub(crate) fn context_sizes(message: &str) -> Option<(u64, u64)> {
    if !message.contains("exceeds the available context size") {
        return None;
    }
    let mut counts = message.split('(').skip(1).filter_map(|part| {
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        let rest = &part[digits.len()..];
        rest.starts_with(" tokens")
            .then(|| digits.parse().ok())
            .flatten()
    });
    Some((counts.next()?, counts.next()?))
}

/// The conversation does not fit `model`'s context of `max` tokens with room for the answer:
/// `needed` tokens, counted by Ollama when `exact`, else the fewest it can be.
pub(crate) fn too_long(model: &str, needed: u64, max: u64, exact: bool) -> ProviderError {
    let about = if exact { "" } else { "at least " };
    ProviderError::new(
        ProviderErrorKind::ContextFull,
        format!(
            "this conversation needs {about}{needed} tokens with room for the answer, more than \
             the {max} tokens {model} can hold: compact the conversation or switch to a model \
             with a larger context"
        ),
    )
}

/// The answer outgrew the context of `num_ctx` tokens, so Ollama dropped part of the
/// conversation to go on and the answer was written without it. At the model's maximum
/// (`capped`) a retry would do the same; else the next call is sized from Ollama's own counts.
pub(crate) fn shifted(num_ctx: u64, capped: bool) -> ProviderError {
    if capped {
        ProviderError::new(
            ProviderErrorKind::ContextFull,
            format!(
                "the answer outgrew the model's whole context ({num_ctx} tokens), so Ollama \
                 dropped the start of the conversation to go on; the answer is not kept: \
                 compact the conversation or switch to a model with a larger context"
            ),
        )
    } else {
        ProviderError::new(
            ProviderErrorKind::Other,
            format!(
                "the answer outgrew the context Papote gave the model ({num_ctx} tokens), so \
                 Ollama dropped the start of the conversation to go on; the answer is not kept. \
                 Retry: the next call gets a larger context"
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProviderErrorKind::*;
    use serde_json::json;

    fn kind(status: Option<u16>, body: Value) -> ProviderErrorKind {
        from_body(status, &body).kind
    }

    #[test]
    fn statuses_and_words_map_to_kinds() {
        let said = |m: &str| json!({ "error": m });
        assert_eq!(kind(Some(401), said("no")), Authentication);
        assert_eq!(kind(Some(429), said("slow down")), RateLimit);
        assert_eq!(kind(Some(500), said("runner stopped")), Unavailable);
        assert_eq!(kind(Some(404), said("model 'x' not found")), Other);
        let full = said("request (19908 tokens) exceeds the available context size (4096 tokens)");
        assert_eq!(kind(Some(400), full.clone()), ContextFull);
        assert_eq!(
            kind(None, full.clone()),
            ContextFull,
            "a line of the stream"
        );
        assert_eq!(
            kind(Some(503), full),
            Unavailable,
            "the status names it first"
        );
        assert_eq!(kind(Some(400), said("bad field")), Other);
    }

    #[test]
    fn the_message_is_ollama_s_text_or_the_status() {
        assert_eq!(message_of(&json!({"error": "boom"}), Some(500)), "boom");
        assert_eq!(message_of(&json!({"error": {"message": "m"}}), None), "m");
        assert_eq!(message_of(&Value::Null, Some(502)), "HTTP 502");
        assert_eq!(message_of(&json!({}), None), "unknown error");
    }

    #[test]
    fn the_counts_of_a_refused_prompt_are_read() {
        let said = "request (19908 tokens) exceeds the available context size (4096 tokens), \
                    try increasing it";
        assert_eq!(context_sizes(said), Some((19_908, 4096)));
        assert_eq!(context_sizes("model 'x' not found"), None);
        assert_eq!(
            context_sizes("request exceeds the available context size"),
            None
        );
    }

    #[test]
    fn a_conversation_too_long_says_so_plainly() {
        let e = too_long("qwen3:4b", 300_000, 262_144, false);
        assert_eq!(e.kind, ContextFull);
        assert!(e.message.contains("at least 300000 tokens"), "{e}");
        assert!(e.message.contains("262144 tokens qwen3:4b can hold"), "{e}");
        assert!(!too_long("m", 5, 4, true).message.contains("at least"));
        assert_eq!(shifted(65_536, true).kind, ContextFull);
        assert_eq!(shifted(65_536, false).kind, Other, "a retry is sized anew");
    }
}
