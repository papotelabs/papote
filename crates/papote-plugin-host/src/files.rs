//! Reading a plugin's files: whole but capped, and hashed while streamed. One way for each, so
//! the manifest, agent files, images and packages are not read four ways.

use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::Path;

/// Why [`read_capped`] gave no bytes.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    /// The file could not be opened or read.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// It holds more than the cap.
    #[error("it is over {0} bytes")]
    TooLarge(u64),
}

/// The bytes of `path`, refused past `max`. One handle is opened and at most `max + 1` bytes
/// read through it, so a file that grows, or is swapped, after a size was looked at is still
/// stopped at the cap, and never read whole first. Blocking.
pub(crate) fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, ReadError> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(max.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(ReadError::TooLarge(max));
    }
    Ok(bytes)
}

/// The text of the plugin's file at `path` under its folder `dir`, refused when it leads
/// outside that folder (a link included) or is over `max` bytes. `what` names it in errors.
/// Blocking.
pub(crate) fn read_text(
    dir: &Path,
    path: &str,
    what: &str,
    max: u64,
) -> Result<String, papote_core::plugin::PluginError> {
    use papote_core::plugin::PluginError;
    let unavailable = |e: io::Error| PluginError::Unavailable(format!("{what} {path}: {e}"));
    let root = dir.canonicalize().map_err(unavailable)?;
    let file = dir.join(path).canonicalize().map_err(unavailable)?;
    if !file.starts_with(&root) {
        return Err(PluginError::Invalid(format!(
            "{what} {path:?} leads outside the plugin folder"
        )));
    }
    let bytes = read_capped(&file, max).map_err(|e| match e {
        ReadError::Io(e) => unavailable(e),
        ReadError::TooLarge(_) => {
            PluginError::Invalid(format!("{what} {path:?} is over {max} bytes"))
        }
    })?;
    String::from_utf8(bytes)
        .map_err(|_| PluginError::Invalid(format!("{what} {path:?} is not UTF-8 text")))
}

/// The SHA-256 of the file at `path`, lowercase hex, streamed (never the whole file in
/// memory). Blocking.
pub(crate) fn sha256_file(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut std::fs::File::open(path)?, &mut hash)?;
    Ok(hex(&hash.finalize()))
}

/// `bytes` as lowercase hex.
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_read_stops_at_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "12345").unwrap();
        assert_eq!(read_capped(&file, 5).unwrap(), b"12345");
        assert!(matches!(read_capped(&file, 4), Err(ReadError::TooLarge(4))));
        assert!(matches!(
            read_capped(&dir.path().join("none"), 4),
            Err(ReadError::Io(_))
        ));
    }

    #[test]
    fn a_file_is_hashed_as_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("abc");
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(hex(&[0, 15, 255]), "000fff");
    }
}
