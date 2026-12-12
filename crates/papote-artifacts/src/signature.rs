//! The shape of an installer's `.sig`, checked before it is signed into the repository.
//!
//! The Tauri build writes the `.sig` as base64 of a minisign signature file:
//!
//! ```text
//! untrusted comment: <text>
//! <base64 of "Ed" or "ED", the 8-byte key id and the 64-byte signature>
//! trusted comment: <text>
//! <base64 of the 64-byte global signature>
//! ```
//!
//! The updater decodes exactly that and verifies it against the app's public key. Only the
//! shape is checked here (the publisher may not hold the public key the app ships): a `.sig`
//! that is empty, truncated or not a signature at all is refused when adding, because once
//! signed into TUF metadata the release is immutable and every `feed` of its channel would
//! fail on it until it is yanked.

use crate::Error;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// Length of the signature line's content: algorithm (2), key id (8), signature (64).
const SIGNATURE_LEN: usize = 74;
/// Length of the global signature, over the signature and the trusted comment.
const GLOBAL_SIGNATURE_LEN: usize = 64;

/// Checks that `text`, a `.sig`'s content, is a minisign signature as Tauri writes it.
/// `file` names the `.sig` in the message.
pub fn check_tauri_signature(file: &str, text: &str) -> Result<(), Error> {
    if shape_holds(text) {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "{file} is not a signature of the Tauri build (base64 of a minisign signature): \
             build again with TAURI_SIGNING_PRIVATE_KEY set, and add the installer with the \
             .sig written beside it."
        )))
    }
}

fn shape_holds(text: &str) -> bool {
    let Ok(decoded) = STANDARD.decode(text.trim()) else {
        return false;
    };
    let Ok(decoded) = String::from_utf8(decoded) else {
        return false;
    };
    let lines: Vec<&str> = decoded.lines().collect();
    let [untrusted, signature, trusted, global] = lines.as_slice() else {
        return false;
    };
    let decodes_to = |line: &str, len: usize| {
        STANDARD
            .decode(line.trim())
            .ok()
            .filter(|bytes| bytes.len() == len)
    };
    untrusted.starts_with("untrusted comment:")
        && trusted.starts_with("trusted comment:")
        && decodes_to(signature, SIGNATURE_LEN)
            .is_some_and(|bytes| bytes.starts_with(b"Ed") || bytes.starts_with(b"ED"))
        && decodes_to(global, GLOBAL_SIGNATURE_LEN).is_some()
}

/// A `.sig` of the right shape over no real key, for tests of the publishing flow.
#[cfg(test)]
pub(crate) fn fake(comment: &str) -> String {
    let mut signature = b"ED".to_vec();
    signature.extend([7u8; SIGNATURE_LEN - 2]);
    let file = format!(
        "untrusted comment: signature from tauri secret key\n{}\ntrusted comment: {comment}\n{}\n",
        STANDARD.encode(signature),
        STANDARD.encode([9u8; GLOBAL_SIGNATURE_LEN])
    );
    STANDARD.encode(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tauri_signature_passes() {
        check_tauri_signature("a.sig", &fake("file:a.exe")).unwrap();
        check_tauri_signature("a.sig", &format!("{}\n", fake("x"))).unwrap();
    }

    #[test]
    fn empty_or_garbage_signatures_are_refused() {
        let plain = "untrusted comment: x\nRWQ=\ntrusted comment: y\nAAAA\n";
        let short = STANDARD.encode("untrusted comment: x\nRUQ=\ntrusted comment: y\nAAAA\n");
        let three_lines = STANDARD.encode("untrusted comment: x\nRUQ=\ntrusted comment: y\n");
        for bad in [
            "",
            "\n",
            "SIG-Papote_1.0.0_x64-setup.exe",
            "not base64!",
            plain,
            &short,
            &three_lines,
            &STANDARD.encode([0xff, 0xfe, 0x00]),
        ] {
            assert!(check_tauri_signature("a.sig", bad).is_err(), "{bad:?}");
        }
    }
}
