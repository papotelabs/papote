//! The per-launch token (wiki: Backend design, Local API security).
//!
//! 32 bytes from the OS random generator, written as 64 lowercase hex characters: inside the
//! 32–128 range both the server and the shell accept. A new one is made for every start of
//! the sidecar, restarts included, so a token seen once is worthless afterwards. It is never
//! logged, never put on a command line or in a file: it goes to the sidecar's stdin and to the
//! shell through the `launch` command, and nowhere else.

use std::fmt;

/// A token for one start of the sidecar. `Debug` hides it, so it cannot leak through a log
/// of a struct holding it.
#[derive(Clone, PartialEq, Eq)]
pub struct LaunchToken(String);

/// The OS random generator failed: without it there is no safe token, so no launch.
#[derive(Debug, thiserror::Error)]
#[error("the OS random generator failed: {0}")]
pub struct RandomFailed(String);

impl LaunchToken {
    /// Makes a fresh token from the OS random generator.
    pub fn generate() -> Result<Self, RandomFailed> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| RandomFailed(e.to_string()))?;
        Ok(Self::from_bytes(&bytes))
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            s.push(char::from(HEX[usize::from(b >> 4)]));
            s.push(char::from(HEX[usize::from(b & 0x0f)]));
        }
        Self(s)
    }

    /// The token text, for the sidecar's stdin and the shell only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for LaunchToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LaunchToken([hidden])")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_64_lowercase_hex_characters() {
        let t = LaunchToken::generate().unwrap();
        assert_eq!(t.expose().len(), 64);
        assert!(
            t.expose()
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        );
    }

    #[test]
    fn is_new_every_time() {
        let a = LaunchToken::generate().unwrap();
        let b = LaunchToken::generate().unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn hex_encoding_is_exact() {
        assert_eq!(
            LaunchToken::from_bytes(&[0x00, 0x0f, 0xa5, 0xff]).expose(),
            "000fa5ff"
        );
    }

    #[test]
    fn debug_never_shows_it() {
        let t = LaunchToken::generate().unwrap();
        let shown = format!("{t:?}");
        assert!(!shown.contains(t.expose()));
    }
}
