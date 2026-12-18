//! PKCE (RFC 7636) with `S256`, and the `state` of an authorize request: random values from
//! the operating system, written in base64url without padding.

use crate::OAuthError;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use papote_core::secret_store::SecretText;
use sha2::{Digest, Sha256};

/// Random bytes of a verifier: 64 characters once written, within RFC 7636's 43 to 128.
const VERIFIER_BYTES: usize = 48;
/// Random bytes of a `state`: 256 bits, well over the 128 asked.
const STATE_BYTES: usize = 32;

/// A new code verifier. Secret until the token request: it is what proves the code is ours.
pub fn new_verifier() -> Result<SecretText, OAuthError> {
    random(VERIFIER_BYTES).map(SecretText::new)
}

/// A new `state`, compared byte for byte with the callback's.
pub fn new_state() -> Result<String, OAuthError> {
    random(STATE_BYTES)
}

/// The `S256` code challenge of `verifier`: base64url of its SHA-256.
pub fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn random(bytes: usize) -> Result<String, OAuthError> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|_| {
        OAuthError::Words("the system gave no random numbers for the sign-in".into())
    })?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_matches_rfc_7636s_example() {
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn verifiers_and_states_are_long_random_and_url_safe() {
        let v = new_verifier().unwrap();
        let len = v.expose().len();
        assert!((43..=128).contains(&len), "{len}");
        let unreserved = |s: &str| {
            s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        };
        assert!(unreserved(v.expose()));
        let (a, b) = (new_state().unwrap(), new_state().unwrap());
        assert_ne!(a, b);
        assert!(a.len() >= 22 && unreserved(&a));
        assert_ne!(new_verifier().unwrap(), v);
    }
}
