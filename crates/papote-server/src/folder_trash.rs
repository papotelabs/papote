//! `workspace.delete` with `deleteFolder`: the workspace's folder moved to the system trash (the
//! Recycle Bin, the freedesktop trash or the macOS Trash) through the `trash` crate.
//!
//! Never deletes for good. A network share has no Recycle Bin and Windows may delete there
//! without asking, so a UNC path, or a mapped drive whose real path is one, is refused before
//! the call; so is a drive or file system root. A folder already gone is done.

use papote_core::create_workspace::FolderError;
use std::io::ErrorKind;
use std::path::{Component, Path, Prefix};
use std::time::Duration;

/// How many times the trash is tried: the plugin processes stopped just before may still hold
/// a file in the folder for a moment (Windows).
const ATTEMPTS: u32 = 3;

/// Why a drive or file system root is refused.
const ROOT: &str = "is the root of a drive";

/// Moves the folder at `path` to the system trash; blocking (COM on Windows), so run it off the
/// async threads. `Ok` when it is gone, or was not there.
pub(crate) fn trash_folder(path: &Path) -> Result<(), FolderError> {
    let shown = path.display();
    let refused = |why: &str| FolderError::Refused(format!("{shown} {why}: nothing was deleted"));
    // Before any access: reading a share whose server is away may take long.
    if let Some(why) = refusal(path) {
        return Err(refused(why));
    }
    let real = match std::fs::canonicalize(path) {
        Ok(real) => real,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(FolderError::Failed(format!("{shown} cannot be read: {e}"))),
    };
    if let Some(why) = refusal(&real).or_else(|| real.parent().is_none().then_some(ROOT)) {
        return Err(refused(why));
    }
    let mut last = String::new();
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(200 * u64::from(attempt)));
        }
        match ::trash::delete(path) {
            Ok(()) | Err(_) if is_gone(path) => return Ok(()),
            Ok(()) => last = "the trash left it in place".into(),
            Err(e) => last = e.to_string(),
        }
    }
    Err(FolderError::Failed(format!(
        "{shown} could not be moved to the trash: {last}; nothing was deleted"
    )))
}

/// Why `path` is refused before it is read: a network share.
fn refusal(path: &Path) -> Option<&'static str> {
    on_network_share(path).then_some("is on a network drive, which has no trash")
}

/// Whether nothing is at `path` any more.
fn is_gone(path: &Path) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound)
}

/// Whether `path` is on a UNC share (Windows only; other systems have no such prefix).
fn on_network_share(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    )
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_folder_already_gone_is_done() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(trash_folder(&tmp.path().join("gone")), Ok(()));
    }

    #[cfg(windows)]
    #[test]
    fn a_mapped_drive_resolved_to_a_share_is_refused() {
        assert!(refusal(Path::new(r"\\?\UNC\server\share\dev")).is_some());
        assert!(refusal(Path::new(r"\\?\C:\Users\me\dev")).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_network_share_is_refused_before_it_is_read() {
        let err = trash_folder(Path::new(r"\\no-such-server\share\dev")).unwrap_err();
        assert!(matches!(err, FolderError::Refused(_)), "{err:?}");
    }
}
