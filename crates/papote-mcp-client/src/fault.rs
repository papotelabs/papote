//! Why a request to a server failed, as the client reasons about it (a `404` that ends a
//! session, an error only the other era answers), and the words it becomes for the person
//! ([`LinkError`]). The words never hold a header Papote sent; the server's own words are cut
//! and kept to one line, with any `Authorization` value they quote ([`hide_authorization`])
//! and any stored secret ([`hide_in_error`]) hidden.

use crate::oauth::SignInChallenge;
use crate::rpc::RpcError;
use papote_core::link::LinkError;
use papote_core::link::secrets::{HIDDEN, hide_secrets};
use papote_core::secret_store::SecretText;
use serde_json::Value;
use std::time::Duration;

/// Most characters of the server's own words quoted in an error.
const MAX_WORDS: usize = 300;

/// A failed request.
#[derive(Debug)]
pub(crate) enum Fault {
    /// No answer within the limit.
    Timeout(Duration),
    /// The address rules refused the connection, in their words.
    Refused(String),
    /// A name resolved only to an address of this computer or the person's network that the
    /// link does not name: the person may confirm it.
    LocalAddress {
        /// The address to confirm.
        address: std::net::IpAddr,
        /// The refusal, in words for the person.
        words: String,
    },
    /// The network failed (no route, a reset, a certificate not valid).
    Network(String),
    /// A `3xx`: never followed.
    Redirect {
        /// The status.
        status: u16,
        /// The `Location` header, as text.
        location: Option<String>,
    },
    /// A `401`, or a `403` for scope: the link needs signing in. The `Bearer` challenge the
    /// server sent, when the fault is its answer (a `403` for scope always has one).
    SignIn(String, Option<Box<SignInChallenge>>),
    /// Another status that is not `2xx`, with the body when it was JSON.
    Status {
        /// The status.
        status: u16,
        /// The body read as JSON.
        body: Option<Value>,
        /// The body as text, quoted only when it is short plain text ([`status_words`]).
        words: String,
        /// The reply's `Content-Type`, as sent.
        content_type: Option<String>,
    },
    /// A body or one event over the size limit.
    TooLarge(usize),
    /// An answer that is not what MCP sends.
    Invalid(String),
    /// A JSON-RPC error answered to the request.
    Rpc(RpcError),
    /// A request in one era met a reply only the other era gives (the fault it was): probe
    /// again.
    OtherEra(Box<Fault>),
    /// A failure already in words for the person.
    Words(String),
    /// The link's credential could not be read (a locked store, a token not set): the port's
    /// own error, passed on as it is. Nothing was sent.
    Credential(LinkError),
}

impl Fault {
    /// Whether the server answered the request (so it is over there and a cancel is useless).
    pub(crate) fn answered(&self) -> bool {
        matches!(
            self,
            Self::Redirect { .. }
                | Self::SignIn(..)
                | Self::Status { .. }
                | Self::Rpc(_)
                | Self::OtherEra(_)
        )
    }

    /// The error the port answers.
    pub(crate) fn into_link_error(self) -> LinkError {
        match self {
            Self::SignIn(words, _) => LinkError::NeedsSignIn(words),
            Self::Credential(error) => error,
            Self::LocalAddress { address, words } => LinkError::LocalAddress { address, words },
            other => LinkError::Failed(other.words()),
        }
    }

    fn words(self) -> String {
        match self {
            Self::Timeout(limit) => format!("did not answer in {}", seconds(limit)),
            Self::Refused(words)
            | Self::LocalAddress { words, .. }
            | Self::Words(words)
            | Self::SignIn(words, _) => words,
            Self::Network(why) => format!("cannot reach the server: {}", server_words(&why)),
            Self::Redirect { status, location } => format!(
                "the server redirected ({status}) to {}: Papote follows no redirect, so change \
                 the link's address",
                location.as_deref().map_or("nowhere".into(), server_words)
            ),
            Self::Status {
                status,
                body,
                words,
                content_type,
            } => status_words(status, body.as_ref(), &words, content_type.as_deref()),
            Self::TooLarge(limit) => format!(
                "the server's answer is over {} MiB",
                limit.div_ceil(1024 * 1024)
            ),
            Self::Invalid(why) => format!("the server's answer is not MCP: {why}"),
            Self::OtherEra(met) => (*met).words(),
            Self::Credential(error) => error.to_string(),
            Self::Rpc(error) => format!(
                "the server answered error {}: {}",
                error.code,
                server_words(&error.message)
            ),
        }
    }
}

/// What a non-`2xx` answer says to the person. The server's words are quoted only when they
/// are a JSON-RPC error's message or short plain text: a web page (by `Content-Type`, or a body
/// starting with `<`), a long text or another type is only described, since a wrong address
/// usually lands on a site's own page and quoting its markup helps nobody.
fn status_words(
    status: u16,
    body: Option<&Value>,
    text: &str,
    content_type: Option<&str>,
) -> String {
    let said = body
        .and_then(|b| b.pointer("/error/message"))
        .and_then(Value::as_str);
    if let Some(message) = said {
        return quoted(status, &server_words(message));
    }
    let kind = content_type
        .and_then(|c| c.split(';').next())
        .map(|c| c.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let trimmed = text.trim();
    let hint = "is this the MCP endpoint's address?";
    if kind.contains("html") || trimmed.starts_with('<') {
        return format!("the server answered {status} with a web page, not MCP: {hint}");
    }
    if body.is_some() || !(kind.is_empty() || kind.starts_with("text/")) {
        return format!("the server answered {status} with a reply that is not MCP: {hint}");
    }
    if trimmed.chars().count() > MAX_WORDS {
        return format!("the server answered {status} with a long text, not MCP: {hint}");
    }
    quoted(status, &server_words(trimmed))
}

/// `the server answered <status>`, then `: <said>` unless it is empty.
fn quoted(status: u16, said: &str) -> String {
    if said.is_empty() {
        format!("the server answered {status}")
    } else {
        format!("the server answered {status}: {said}")
    }
}

/// `10 s`, or `250 ms` under a second.
fn seconds(limit: Duration) -> String {
    if limit.as_secs() == 0 {
        format!("{} ms", limit.as_millis())
    } else {
        format!("{} s", limit.as_secs())
    }
}

/// A server's text, safe to show: one line, controls made spaces, any `Authorization` value
/// hidden ([`hide_authorization`]), cut to [`MAX_WORDS`].
pub(crate) fn server_words(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let line = hide_authorization(&line);
    if line.chars().count() <= MAX_WORDS {
        return line;
    }
    let cut: String = line.chars().take(MAX_WORDS).collect();
    format!("{cut}…")
}

/// Shortest word after a bare `Bearer` taken for a token: shorter ones are the words of a
/// sentence ("a bearer token"), or a challenge's `realm=`.
const MIN_BEARER_TOKEN: usize = 8;

/// `text` with the value of every `Authorization` it quotes hidden: after `Authorization`
/// and a `:` or `=` (and a scheme such as `Bearer `, kept), and after a bare `Bearer ` a word
/// of at least [`MIN_BEARER_TOKEN`] characters. A server that echoes the request's headers
/// thus never shows the credential.
pub(crate) fn hide_authorization(text: &str) -> String {
    // ASCII lowering keeps every byte where it was, so indices into `lower` fit `text`.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some((start, word)) = next_marker(&lower, at) {
        let mut value = start + word.len();
        let separators = leading(&text[value..], |c| {
            matches!(c, ' ' | ':' | '=' | '"' | '\'')
        });
        let assigned = separators.contains([':', '=']);
        value += separators.len();
        let min = if word == "authorization" {
            if !assigned {
                out.push_str(&text[at..value]);
                at = value;
                continue;
            }
            let scheme = leading(&text[value..], |c| c.is_ascii_alphabetic());
            if !scheme.is_empty() && text[value + scheme.len()..].starts_with(' ') {
                value += scheme.len() + leading(&text[value + scheme.len()..], |c| c == ' ').len();
            }
            1
        } else {
            MIN_BEARER_TOKEN
        };
        let token = leading(&text[value..], |c| {
            !c.is_whitespace() && !matches!(c, '"' | '\'' | ',' | ';' | '}' | ')' | '\\')
        });
        out.push_str(&text[at..value]);
        at = value;
        if token.chars().count() >= min {
            out.push_str(HIDDEN);
            at += token.len();
        }
    }
    out.push_str(&text[at..]);
    out
}

/// The first `authorization` or `bearer` in `lower` from `from` that starts a word.
fn next_marker(lower: &str, from: usize) -> Option<(usize, &'static str)> {
    ["authorization", "bearer"]
        .into_iter()
        .filter_map(|word| {
            let mut search = from;
            while let Some(i) = lower[search..].find(word) {
                let start = search + i;
                let starts_word = lower[..start]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric());
                if starts_word {
                    return Some((start, word));
                }
                search = start + word.len();
            }
            None
        })
        .min()
}

/// The longest beginning of `text` whose characters all pass `keep`.
fn leading(text: &str, keep: impl Fn(char) -> bool) -> &str {
    let end = text.find(|c| !keep(c)).unwrap_or(text.len());
    &text[..end]
}

/// `error` as it may be shown: its words cleaned of every value in `hidden` (the stored
/// secrets, [`hide_secrets`]). Its server words already had their `Authorization` hidden.
pub(crate) fn hide_in_error(error: LinkError, hidden: &[SecretText]) -> LinkError {
    match error {
        LinkError::Failed(words) => LinkError::Failed(hide_secrets(&words, hidden)),
        LinkError::NeedsSignIn(words) => LinkError::NeedsSignIn(hide_secrets(&words, hidden)),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_web_page_or_a_long_body_is_described_not_quoted() {
        let said = |text: &str, content_type: Option<&str>| {
            Fault::Status {
                status: 405,
                body: serde_json::from_str(text).ok(),
                words: text.into(),
                content_type: content_type.map(Into::into),
            }
            .into_link_error()
            .to_string()
        };
        let page = "<!doctype html><html><head><title>Example Domain</title></head></html>";
        let expected = "the server answered 405 with a web page, not MCP: is this the MCP \
                        endpoint's address?";
        assert_eq!(said(page, Some("text/html; charset=UTF-8")), expected);
        assert_eq!(said(page, None), expected, "by its first character");
        assert_eq!(said("hello", Some("text/html")), expected, "by its type");
        assert_eq!(said("Method Not Allowed", Some("text/plain")), {
            "the server answered 405: Method Not Allowed"
        });
        assert_eq!(said("", None), "the server answered 405");
        let long = said(&"x".repeat(400), Some("text/plain"));
        assert!(
            long.contains("long text") && !long.contains("xxx"),
            "{long}"
        );
        let other = said("{}", Some("application/json"));
        assert!(
            other.contains("not MCP") && !other.contains("{}"),
            "{other}"
        );
    }

    #[test]
    fn faults_read_as_words() {
        let words = |f: Fault| f.into_link_error().to_string();
        assert_eq!(
            words(Fault::Timeout(Duration::from_secs(10))),
            "did not answer in 10 s"
        );
        let redirect = Fault::Redirect {
            status: 307,
            location: Some("http://10.0.0.1/\nx".into()),
        };
        assert!(words(redirect).contains("redirected (307) to http://10.0.0.1/ x:"));
        let status = Fault::Status {
            status: 400,
            body: Some(json!({ "error": { "code": 1, "message": "bad\trequest" } })),
            words: String::new(),
            content_type: None,
        };
        assert_eq!(words(status), "the server answered 400: bad request");
        assert!(matches!(
            Fault::SignIn("sign in".into(), None).into_link_error(),
            LinkError::NeedsSignIn(_)
        ));
        assert_eq!(server_words(&"x".repeat(400)).chars().count(), 301);
        assert_eq!(
            words(Fault::TooLarge(4 * 1024 * 1024)),
            "the server's answer is over 4 MiB"
        );
    }
}
