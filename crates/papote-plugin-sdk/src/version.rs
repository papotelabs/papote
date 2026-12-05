//! A content's version: the first 6 bytes of its SHA-256, as 12 hex digits. A file's version is
//! computed from what it holds, never kept as a counter in it, so a writer that read version `v`
//! can refuse to write over a file that is no longer `v` (feature `version`).

use sha2::{Digest, Sha256};

/// The version of `bytes`.
pub fn version_of(bytes: &[u8]) -> String {
    let mut h = Hasher::default();
    h.update(bytes);
    h.finish()
}

/// A version computed piece by piece, as a file is read.
#[derive(Default)]
pub struct Hasher(Sha256);

impl Hasher {
    /// Adds the next bytes.
    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    /// The version of everything added.
    pub fn finish(self) -> String {
        self.0.finalize()[..6]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_twelve_hex_digits_of_sha256_however_the_bytes_come() {
        // SHA-256("abc") = ba7816bf8f01cfea…
        assert_eq!(version_of(b"abc"), "ba7816bf8f01");
        let mut h = Hasher::default();
        h.update(b"a");
        h.update(b"bc");
        assert_eq!(h.finish(), version_of(b"abc"));
        assert_eq!(version_of(b"").len(), 12);
    }
}
