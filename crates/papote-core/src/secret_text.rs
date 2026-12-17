//! Secret-shaped text written as `[redacted]`: the one redactor the conversation export
//! ([`crate::export`]) and the window console's store ([`crate::window_console`]) share, so a
//! form one of them catches the other does too. Pure string work, best effort: a secret in a
//! shape no rule knows goes through.
//!
//! What it takes:
//! - a token of a well-known service: one of [`TOKEN_PREFIXES`] followed by at least
//!   [`TOKEN_MIN_BODY`] token characters holding a digit, starting at a word boundary;
//! - `Bearer ` and at least [`TOKEN_MIN_BODY`] token characters (`Bearer ` is kept);
//! - a JSON web token (`eyJ…` with two dots, at least three times [`TOKEN_MIN_BODY`] long);
//! - the rest of an `authorization:` header line (`Basic …` included);
//! - the value after `token=`, `password=`, `secret=`, `api_key=` or `apikey=` (and names
//!   ending so, `access_token=`);
//! - with [`HexRuns::Redact`], runs of 32 or more hex characters (the launch token, hashes).

use regex::Regex;
use std::sync::LazyLock;

/// What stands where a value was left out.
pub const REDACTED: &str = "[redacted]";

/// Token prefixes of well-known services; one followed by a long run of token characters
/// holding a digit is taken for a key.
pub const TOKEN_PREFIXES: [&str; 18] = [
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
    "xoxr-",
    "AKIA",
    "AIza",
    "hf_",
    "npm_",
];

/// Shortest body after a prefix (or after `Bearer `) that is taken for a key.
pub const TOKEN_MIN_BODY: usize = 16;

/// Whether runs of 32 or more hex characters go too. They hold the launch token and keys,
/// but also commit hashes and digests, which a shared conversation needs to stay readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexRuns {
    /// Redacted (the window console: its text is read by an agent, never shared).
    Redact,
    /// Kept (the export: a transcript of code work quotes commits and digests).
    Keep,
}

/// `text` with every secret this module knows written as [`REDACTED`].
pub fn redact(text: &str, hex: HexRuns) -> String {
    let mut out = scrub_tokens(text);
    for rule in RULES.iter() {
        if let std::borrow::Cow::Owned(changed) = rule.pattern.replace_all(&out, rule.with) {
            out = changed;
        }
    }
    if hex == HexRuns::Redact
        && let std::borrow::Cow::Owned(changed) = HEX.replace_all(&out, REDACTED)
    {
        out = changed;
    }
    out
}

/// A secret pattern and what replaces a match (`${1}` keeps the name before the value).
struct Rule {
    pattern: Regex,
    with: &'static str,
}

#[allow(clippy::expect_used)] // the patterns are literals, checked by the tests below
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a literal pattern of the secret rules")
}

static RULES: LazyLock<[Rule; 2]> = LazyLock::new(|| {
    [
        // The whole header line after `authorization:`.
        Rule {
            pattern: pattern(r"(?i)(authorization:)[ \t]*[^\r\n]+"),
            with: "${1} [redacted]",
        },
        // The value after `token=` and its kin.
        Rule {
            pattern: pattern(r#"(?i)(token=|password=|secret=|api_?key=)(["']?)[^\s&"',;]+"#),
            with: "${1}${2}[redacted]",
        },
    ]
});

static HEX: LazyLock<Regex> = LazyLock::new(|| pattern(r"[0-9a-fA-F]{32,}"));

/// `text` with every token-shaped run (a known service prefix, `Bearer …`, a JWT) replaced
/// by [`REDACTED`].
fn scrub_tokens(text: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_token_shape_is_redacted() {
        // Built at runtime so no token-shaped literal sits in the source.
        let jwt = [
            "eyJhbGciOiJIUzI1NiJ9",
            "eyJzdWIiOiIxMjM0In0",
            "c2lnbmF0dXJl",
        ]
        .join(".");
        for secret in [
            jwt.as_str(),
            "sk-ant-api03-abcdefghijklmnop1234",
            "ghp_abcdefghijklmnopqrstuvwxyz0123456789",
            "gho_abcdefghijklmnopqrstuvwxyz0123456789",
            "github_pat_11ABCDEFG0abcdefghij_klmnopqrstuvwxyz",
            "xoxb-123456789012-abcdefghijkl",
            "xoxr-123456789012-abcdefghijkl",
            "AKIAIOSFODNN7EXAMPLE",
            concat!("glpat", "-abcdefghij0123456789"),
        ] {
            let text = format!("before {secret} after");
            assert_eq!(redact(&text, HexRuns::Keep), "before [redacted] after");
        }
    }

    #[test]
    fn headers_and_assignments_are_redacted() {
        for (text, want) in [
            ("Authorization: Bearer abc123", "Authorization: [redacted]"),
            (
                "curl -H \"authorization: Basic dXNlcjpwdw==\"",
                "curl -H \"authorization: [redacted]",
            ),
            ("token=abc123&x=1", "token=[redacted]&x=1"),
            ("PASSWORD=hunter2 ok", "PASSWORD=[redacted] ok"),
            ("secret=\"s3cr3t\"", "secret=\"[redacted]\""),
            (
                "api_key=k1 apikey=k2",
                "api_key=[redacted] apikey=[redacted]",
            ),
            ("access_token=zzz", "access_token=[redacted]"),
            (
                "DATABASE_URL=postgres://u@h/db?password=hunter2",
                "DATABASE_URL=postgres://u@h/db?password=[redacted]",
            ),
        ] {
            assert_eq!(redact(text, HexRuns::Keep), want, "{text}");
        }
    }

    #[test]
    fn hex_runs_go_only_when_asked() {
        let hex = "0123456789abcdef0123456789ABCDEF";
        let text = format!("commit {hex}{hex}");
        assert_eq!(redact(&text, HexRuns::Redact), "commit [redacted]");
        assert_eq!(redact(&text, HexRuns::Keep), text);
    }

    #[test]
    fn ordinary_text_is_untouched() {
        for text in [
            "TypeError: Cannot read properties of undefined (reading 'x')",
            "GET http://127.0.0.1:1420/api failed with 500",
            "a hex value 0123456789abcdef is short",
            "the task-force risk-free sk-short token is not set",
            "pip install sk-learn-something-else-long",
            "desk-0123456789abcdefghijk",
            "Bearer short",
            "maxTokens=5 and tokens=3",
            "commit 4e1c2a9 fixed it",
        ] {
            assert_eq!(redact(text, HexRuns::Redact), text);
        }
    }
}
