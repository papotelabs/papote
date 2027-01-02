//! Checks made before a WebSocket opens: `Host`, `Origin` and the per-launch token.
//!
//! The token travels in `Sec-WebSocket-Protocol` (a browser cannot set other headers on a
//! WebSocket), as the entry `token.<hex>` beside the protocol name `papote.v1`; the server
//! answers with `papote.v1` only, so the token is never echoed. It is never logged either.

use crate::sessions::{SessionWatch, Sessions, constant_time_eq};
use std::fmt;
use std::sync::Arc;

/// The subprotocol the server selects.
pub const PROTOCOL: &str = "papote.v1";

/// Prefix of the subprotocol entry carrying the token.
pub const TOKEN_PREFIX: &str = "token.";

/// Most `token.*` entries a handshake may carry: the key and a session.
pub const MAX_TOKEN_ENTRIES: usize = 2;

/// Origins of the Tauri webview: `http://tauri.localhost` on Windows, `tauri://localhost` on
/// macOS and Linux.
pub const TAURI_ORIGINS: [&str; 2] = ["http://tauri.localhost", "tauri://localhost"];

/// Fewest different hex digits a remote backend's key must hold.
pub const MIN_DISTINCT_DIGITS: usize = 8;

/// What the start says of a key that is plainly not random; it never shows the key.
pub const WEAK_KEY_ADVICE: &str = "the access key is plainly not random (too few different digits, or a short block repeated): make one with `openssl rand -hex 32`";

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
        // A key file saved by Notepad starts with a byte order mark.
        let t = text.strip_prefix('\u{feff}').unwrap_or(text).trim();
        let ok = (32..=128).contains(&t.len())
            && t.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
        if ok {
            Ok(Self(t.to_owned()))
        } else {
            Err(BadToken)
        }
    }

    /// Whether the key is plainly not random: fewer than [`MIN_DISTINCT_DIGITS`] different
    /// digits, or one block of 1 to 8 characters repeated to the end (`0000…`, `abab…`). Only a
    /// remote backend asks: the rate limiter never slows guessing there, so the key's entropy is
    /// what keeps it safe.
    pub fn is_plainly_not_random(&self) -> bool {
        let t = self.0.as_bytes();
        let distinct = (0..16u8)
            .filter(|d| {
                t.iter()
                    .any(|b| char::from(*b).to_digit(16) == Some(u32::from(*d)))
            })
            .count();
        let repeated = (1..=8).any(|n| (n..t.len()).all(|i| t[i] == t[i - n]));
        distinct < MIN_DISTINCT_DIGITS || repeated
    }

    /// The key's text, for what must hand it to the person (the phone pairing's address). Never
    /// logged, never put in an error.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }

    /// Compares in time independent of where the first difference is.
    pub(crate) fn matches(&self, other: &str) -> bool {
        constant_time_eq(&self.0, other)
    }

    /// A one-way fingerprint of the key, in hex: HMAC-SHA256 keyed by the key over `label`. Kept
    /// to tell a changed key at the next start (the Web Push subscriptions go with the key that
    /// signed their browsers in); it gives nothing of the key.
    pub(crate) fn fingerprint(&self, label: &[u8]) -> String {
        use aws_lc_rs::hmac;
        let tag = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, self.0.as_bytes()), label);
        tag.as_ref().iter().map(|b| format!("{b:02x}")).collect()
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
    /// The `Host` accepted: `127.0.0.1:<port>` for the local sidecar, the public origin's
    /// `host[:port]` in remote mode.
    pub host: String,
    /// The access key (the desktop app's token). A gate with `sessions` takes it at the session
    /// endpoint only, never on a WebSocket.
    pub token: Token,
    /// Allowed `Origin` values.
    pub origins: Vec<String>,
    /// The sessions that open a socket in a remote backend, where the key does not; `None` (the
    /// local sidecar): only the key does.
    pub sessions: Option<Arc<Sessions>>,
}

/// What opened the socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Credential {
    /// The access key.
    Key,
    /// A live session (a remote backend).
    Session,
}

/// Why a handshake was refused. The text is safe to log: it never holds the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// HTTP status: 403 for `Host`/`Origin`, 401 for the token (the front door answers 429
    /// instead while the rate limit is on).
    pub status: u16,
    /// For the log line.
    pub reason: String,
    /// A credential was presented and was wrong (or absent): counts for the rate limit.
    pub bad_credential: bool,
    /// How many failures the limiter counts for it: one for each wrong `token.*` entry (at
    /// least one when a credential was wrong or absent), none when `bad_credential` is false.
    pub failures: u32,
    /// The failures count for the address only, not in the global total (a crafted request:
    /// too many `token.*` entries).
    pub ip_only: bool,
}

impl Refusal {
    /// A refusal that is no failed credential (a wrong `Host` or `Origin`): never counted.
    pub fn not_a_credential(status: u16, reason: String) -> Self {
        Self {
            status,
            reason,
            bad_credential: false,
            failures: 0,
            ip_only: false,
        }
    }
}

impl Gate {
    /// The gate of the local sidecar: `Host` is `127.0.0.1:<port>`, no sessions.
    pub fn local(port: u16, token: Token, origins: Vec<String>) -> Self {
        Self {
            host: format!("127.0.0.1:{port}"),
            token,
            origins,
            sessions: None,
        }
    }

    /// Checks the three headers (values as received, `None` if absent). A right credential
    /// always passes: the rate limiter only decides how a wrong one is answered, never whether a
    /// right one opens.
    pub fn check(
        &self,
        host: Option<&str>,
        origin: Option<&str>,
        protocols: Option<&str>,
    ) -> Result<Credential, Refusal> {
        if !host.is_some_and(|h| h.eq_ignore_ascii_case(&self.host)) {
            return Err(Refusal::not_a_credential(403, format!("bad Host {host:?}")));
        }
        if !origin.is_some_and(|o| self.origins.iter().any(|a| a == o)) {
            return Err(Refusal::not_a_credential(
                403,
                format!("bad Origin {origin:?}"),
            ));
        }
        let entries: Vec<&str> = protocols
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .collect();
        let presented: Vec<&str> = entries
            .iter()
            .filter_map(|e| e.strip_prefix(TOKEN_PREFIX))
            .collect();
        // More than a key and a session is a crafted request, not a guess: refused unread, and
        // counted as one failure of its address (never more, never in the global total: a
        // request must not be a cheap way to lock anyone out).
        if presented.len() > MAX_TOKEN_ENTRIES {
            return Err(Refusal {
                status: 401,
                reason: format!(
                    "{} token entries: at most {MAX_TOKEN_ENTRIES}",
                    presented.len()
                ),
                bad_credential: true,
                failures: 1,
                ip_only: true,
            });
        }
        let mut credential = None;
        let mut wrong = 0u32;
        // Every entry is compared with every credential: no early exit.
        for presented in presented {
            // A remote backend (the one with sessions) takes a session only: its key is traded
            // for one with `POST /papote/session`, so it never travels in this header, which
            // proxies log. The key is still compared, so the time does not tell it apart.
            let is_key = self.token.matches(presented) & self.sessions.is_none();
            let is_session = self.sessions.as_ref().is_some_and(|s| s.is_live(presented));
            if is_key {
                credential = Some(Credential::Key);
            } else if is_session {
                credential = credential.or(Some(Credential::Session));
            } else {
                wrong += 1;
            }
        }
        match credential {
            Some(c) if entries.contains(&PROTOCOL) => Ok(c),
            _ => Err(Refusal {
                status: 401,
                reason: "missing or wrong token".into(),
                bad_credential: true,
                failures: wrong.max(1),
                ip_only: false,
            }),
        }
    }

    /// The watch on the session that opened a socket, among the `token.*` entries of
    /// `protocols`; `None` when no entry is a live session.
    pub fn watch_session(&self, protocols: Option<&str>) -> Option<SessionWatch> {
        let sessions = self.sessions.as_ref()?;
        let mut found = None;
        for entry in protocols.unwrap_or_default().split(',').map(str::trim) {
            if let Some(w) = entry
                .strip_prefix(TOKEN_PREFIX)
                .and_then(|t| sessions.watch(t))
            {
                found = Some(w);
            }
        }
        found
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
