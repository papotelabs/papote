//! The key of finding ids: a per-repository secret salt kept in the plugin's data folder (never in
//! the repository), so an id cannot be tested against a guessed secret by anyone who only holds
//! the committed allowlist or a report. An id is an HMAC-SHA-256 under it (`report::fingerprint`).

use std::cell::RefCell;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;

use sha2::{Digest as _, Sha256};

/// The salt's file, in the plugin's data folder.
pub const SALT_FILE: &str = "id-salt";

const BLOCK: usize = 64;

thread_local! {
    /// The salt in force; the plugin runs on one thread, and each native test is its own.
    static SALT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Reads the salt in `data` (making one the first time) and puts it in force. A salt that cannot be
/// kept on disk still holds for this run, so ids stay stable until the plugin restarts.
pub fn load(data: &Path) {
    let path = data.join(SALT_FILE);
    let kept =
        std::fs::read_to_string(&path).ok().map(|text| text.trim().to_owned()).filter(|text| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()));
    let salt = kept.unwrap_or_else(|| {
        let fresh = fresh_salt();
        let _ = crate::store::write_atomic(&path, fresh.as_bytes());
        fresh
    });
    SALT.with(|cell| *cell.borrow_mut() = salt.into_bytes());
}

/// 64 hex digits from the standard library's randomly keyed hasher, mixed with the clock.
fn fresh_salt() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
    let mut hasher = Sha256::new();
    for round in 0..8_u8 {
        let mut random = RandomState::new().build_hasher();
        random.write_u8(round);
        hasher.update(random.finish().to_le_bytes());
    }
    hasher.update(nanos.to_le_bytes());
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// HMAC-SHA-256 of `message` under the salt in force.
pub fn mac(message: &[u8]) -> [u8; 32] {
    SALT.with(|cell| hmac(&cell.borrow(), message))
}

fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0_u8; BLOCK];
    if key.len() > BLOCK {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner: Vec<u8> = block.iter().map(|byte| byte ^ 0x36).collect();
    let outer: Vec<u8> = block.iter().map(|byte| byte ^ 0x5c).collect();
    let mut first = Sha256::new();
    first.update(&inner);
    first.update(message);
    let mut second = Sha256::new();
    second.update(&outer);
    second.update(first.finalize());
    second.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn hmac_matches_the_rfc_4231_vectors() {
        assert_eq!(hex(&hmac(&[0x0b; 20], b"Hi There")), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        assert_eq!(hex(&hmac(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn the_salt_is_made_once_kept_and_read_again() {
        let dir = std::env::temp_dir().join(format!("papote-salt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        load(&dir);
        let first = mac(b"x");
        let text = std::fs::read_to_string(dir.join(SALT_FILE)).unwrap();
        assert_eq!(text.len(), 64);
        SALT.with(|cell| cell.borrow_mut().clear());
        load(&dir);
        assert_eq!(mac(b"x"), first);
        std::fs::write(dir.join(SALT_FILE), "z").unwrap();
        load(&dir);
        assert_ne!(mac(b"x"), first, "a damaged salt is replaced");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
