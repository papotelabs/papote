//! Checks made before a WebSocket opens: `Host`, `Origin` and the per-launch token.
//!
//! The token travels in `Sec-WebSocket-Protocol` (a browser cannot set other headers on a
//! WebSocket), as the entry `token.<hex>` beside the protocol name `papote.v1`; the server
//! answers with `papote.v1` only, so the token is never echoed. It is never logged either.

use std::fmt;

/// The subprotocol the server selects.
pub const PROTOCOL: &str = "papote.v1";

/// Prefix of the subprotocol entry carrying the token.
pub const TOKEN_PREFIX: &str = "token.";

/// Origins of the Tauri webview: `http://tauri.localhost` on Windows, `tauri://localhost` on
/// macOS and Linux.
pub const TAURI_ORIGINS: [&str; 2] = ["http://tauri.localhost", "tauri://localhost"];

/// The per-launch token: 32 to 128 lowercase hex characters. Its `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

/// The token text is not hex of the right length.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the token must be 32 to 128 lowercase hex characters")]
pub struct BadToken;

impl Token {
    /// Checks the token's shape.
    pub fn parse(text: &str) -> Result<Self, BadToken> {
        let t = text.trim();
        let ok = (32..=128).contains(&t.len())
            && t.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
        if ok {
            Ok(Self(t.to_owned()))
        } else {
            Err(BadToken)
        }
    }

    /// Compares in time independent of where the first difference is.
    fn matches(&self, other: &str) -> bool {
        let (a, b) = (self.0.as_bytes(), other.as_bytes());
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token([hidden])")
    }
}

/// What the handshake is checked against.
#[derive(Debug, Clone)]
pub struct Gate {
    /// The port the server listens on (for the `Host` check).
    pub port: u16,
    /// The token of this launch.
    pub token: Token,
    /// Allowed `Origin` values.
    pub origins: Vec<String>,
}

/// Why a handshake was refused. The text is safe to log: it never holds the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// HTTP status: 403 for `Host`/`Origin`, 401 for the token.
    pub status: u16,
    /// For the log line.
    pub reason: String,
}

impl Gate {
    /// Checks the three headers (values as received, `None` if absent).
    pub fn check(
        &self,
        host: Option<&str>,
        origin: Option<&str>,
        protocols: Option<&str>,
    ) -> Result<(), Refusal> {
        let expected_host = format!("127.0.0.1:{}", self.port);
        if host != Some(expected_host.as_str()) {
            return Err(Refusal {
                status: 403,
                reason: format!("bad Host {host:?}"),
            });
        }
        if !origin.is_some_and(|o| self.origins.iter().any(|a| a == o)) {
            return Err(Refusal {
                status: 403,
                reason: format!("bad Origin {origin:?}"),
            });
        }
        let entries: Vec<&str> = protocols
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .collect();
        let token_ok = entries
            .iter()
            .filter_map(|e| e.strip_prefix(TOKEN_PREFIX))
            .any(|t| self.token.matches(t));
        if !entries.contains(&PROTOCOL) || !token_ok {
            return Err(Refusal {
                status: 401,
                reason: "missing or wrong token".into(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "0123456789abcdef0123456789abcdef";

    fn gate() -> Gate {
        Gate {
            port: 4100,
            token: Token::parse(T).unwrap(),
            origins: vec!["http://tauri.localhost".into()],
        }
    }

    fn protocols(token: &str) -> String {
        format!("{PROTOCOL}, {TOKEN_PREFIX}{token}")
    }

    #[test]
    fn accepts_the_right_headers() {
        let p = protocols(T);
        assert!(
            gate()
                .check(
                    Some("127.0.0.1:4100"),
                    Some("http://tauri.localhost"),
                    Some(&p)
                )
                .is_ok()
        );
    }

    #[test]
    fn refuses_host_origin_and_token() {
        let g = gate();
        let p = protocols(T);
        let host = g.check(
            Some("localhost:4100"),
            Some("http://tauri.localhost"),
            Some(&p),
        );
        assert_eq!(host.unwrap_err().status, 403);
        let origin = g.check(
            Some("127.0.0.1:4100"),
            Some("https://evil.example"),
            Some(&p),
        );
        assert_eq!(origin.unwrap_err().status, 403);
        assert_eq!(
            g.check(Some("127.0.0.1:4100"), None, Some(&p))
                .unwrap_err()
                .status,
            403
        );
        let wrong = protocols(&T.replace('0', "1"));
        let refused = g
            .check(
                Some("127.0.0.1:4100"),
                Some("http://tauri.localhost"),
                Some(&wrong),
            )
            .unwrap_err();
        assert_eq!(refused.status, 401);
        assert!(!refused.reason.contains(T));
        let bare = format!("{TOKEN_PREFIX}{T}");
        assert_eq!(
            g.check(
                Some("127.0.0.1:4100"),
                Some("http://tauri.localhost"),
                Some(&bare)
            )
            .unwrap_err()
            .status,
            401
        );
    }

    #[test]
    fn tokens_are_hex_and_hidden() {
        assert!(Token::parse("short").is_err());
        assert!(Token::parse(&T.to_uppercase()).is_err());
        assert_eq!(format!("{:?}", Token::parse(T).unwrap()), "Token([hidden])");
    }
}
