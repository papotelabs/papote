//! Reading and scrubbing what a service answers: capped bodies, error bodies as JSON, and the
//! key removed from text that may echo it.

use futures_util::{Stream, StreamExt};
use papote_core::provider::{ProviderError, ProviderErrorKind};
use serde_json::Value;

/// The error of a reply cut at the output token limit while it was calling the tool `name`:
/// its arguments are unfinished, so the call cannot be made.
pub fn cut_in_tool_call(name: &str) -> ProviderError {
    let name = if name.is_empty() { "(unnamed)" } else { name };
    ProviderError::new(
        ProviderErrorKind::Other,
        format!(
            "the reply was cut at the token limit during a call to the tool `{name}`, so the call is unfinished; raise the output limit or ask for a smaller step"
        ),
    )
}

/// The most of an error response's body that is read. A real error is a few hundred bytes; a
/// compromised endpoint or a proxy could stream without end, and the read timeout restarts with
/// every chunk.
pub const MAX_ERROR_BODY: usize = 64 * 1024;

/// Removes the key from text that may echo it (error bodies, transport errors).
pub fn scrub(text: &str, key: Option<&str>) -> String {
    match key {
        Some(k) if !k.is_empty() => text.replace(k, "[redacted]"),
        _ => text.to_owned(),
    }
}

/// The bytes of `body` up to `limit`, and whether there were more (then the rest is not read
/// and the bytes are those before the chunk that crossed the limit). A transport error ends
/// the read with what came before it.
pub async fn read_capped<S, E>(body: S, limit: usize) -> (Vec<u8>, bool)
where
    S: Stream<Item = Result<bytes::Bytes, E>>,
{
    let mut body = std::pin::pin!(body);
    let mut out = Vec::new();
    while let Some(Ok(chunk)) = body.next().await {
        if out.len() + chunk.len() > limit {
            return (out, true);
        }
        out.extend_from_slice(&chunk);
    }
    (out, false)
}

/// The JSON of an error response's body, read up to [`MAX_ERROR_BODY`], and the note to add to
/// its message when the body was longer (a cut-off body is not JSON: the status alone then says
/// the kind, and the value is `null`). A body that is not JSON is `null` too.
pub async fn error_json<S, E>(body: S) -> (Value, Option<String>)
where
    S: Stream<Item = Result<bytes::Bytes, E>>,
{
    let (text, exceeded) = read_capped(body, MAX_ERROR_BODY).await;
    if exceeded {
        let note = format!(
            "the error response is longer than {} KiB and was dropped",
            MAX_ERROR_BODY / 1024
        );
        return (Value::Null, Some(note));
    }
    (serde_json::from_slice(&text).unwrap_or(Value::Null), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use futures_util::stream;

    #[test]
    fn a_cut_tool_call_says_the_token_limit_and_the_tool() {
        let e = cut_in_tool_call("files__write");
        assert_eq!(e.kind, ProviderErrorKind::Other);
        assert!(e.message.contains("cut at the token limit"), "{e}");
        assert!(e.message.contains("`files__write`"), "{e}");
        assert!(cut_in_tool_call("").message.contains("(unnamed)"));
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

    #[tokio::test]
    async fn a_body_is_read_up_to_its_cap_and_no_further() {
        let endless = stream::repeat_with(|| Ok::<_, ()>(Bytes::from_static(&[b'x'; 4096])));
        let (body, exceeded) = read_capped(endless, MAX_ERROR_BODY).await;
        assert!(exceeded && body.len() <= MAX_ERROR_BODY);
        let short = stream::iter([Ok::<_, ()>(Bytes::from_static(b"ab")), Err(())]);
        let (body, exceeded) = read_capped(short, 10).await;
        assert_eq!((body.as_slice(), exceeded), (&b"ab"[..], false));
    }

    #[tokio::test]
    async fn an_error_body_is_json_or_null_with_a_note_when_too_long() {
        let json = stream::iter([Ok::<_, ()>(Bytes::from_static(br#"{"error":"x"}"#))]);
        let (value, note) = error_json(json).await;
        assert_eq!((value["error"].as_str(), note), (Some("x"), None));
        let text = stream::iter([Ok::<_, ()>(Bytes::from_static(b"<html>"))]);
        assert_eq!(error_json(text).await, (Value::Null, None));
        let endless = stream::repeat_with(|| Ok::<_, ()>(Bytes::from_static(&[b'x'; 4096])));
        let (value, note) = error_json(endless).await;
        assert_eq!(value, Value::Null);
        assert!(note.is_some_and(|n| n.contains("64 KiB")));
    }
}
