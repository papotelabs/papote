//! The system trash: the Recycle Bin, the freedesktop trash or the macOS Trash, through the
//! `trash` crate. Never deletes for good.

use std::io;
use std::path::{Component, Path, Prefix};

use super::Failure;

/// Moves `path` to the system trash. Never deletes for good: a network share (a UNC path, which
/// has no Recycle Bin and where Windows may delete without asking) is refused before the call.
pub(super) fn system_trash(path: &Path) -> Result<(), Failure> {
    if on_network_share(path) {
        return Err(Failure::Unsupported(
            "this drive has no trash: nothing was deleted".into(),
        ));
    }
    ::trash::delete(path).map_err(|e| trash_failure(&e, path))
}

/// Whether `path` is on a UNC share (Windows only; other systems have no such prefix).
pub(super) fn on_network_share(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    )
}

/// What the trash crate's error means for the plugin: an item gone meanwhile is not found, a
/// message saying the volume has no trash is unsupported, anything else failed.
pub(super) fn trash_failure(e: &::trash::Error, path: &Path) -> Failure {
    if matches!(std::fs::symlink_metadata(path), Err(m) if m.kind() == io::ErrorKind::NotFound) {
        return Failure::NotFound("it is not there any more".into());
    }
    let text = e.to_string();
    let lower = text.to_lowercase();
    if [
        "no trash",
        "not supported",
        "unsupported",
        "cannot be recycled",
    ]
    .iter()
    .any(|m| lower.contains(m))
    {
        return Failure::Unsupported(text);
    }
    Failure::Failed(text)
}
