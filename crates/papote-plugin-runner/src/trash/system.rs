//! The system trash: the Recycle Bin, the freedesktop trash or the macOS Trash, through the
//! `trash` crate. Never deletes for good.

use std::io;
use std::path::{Component, Path, Prefix};

use super::Failure;

/// Moves `path` to the system trash. Never deletes for good: a network share (a UNC path or a
/// drive letter mapped to one, which have no Recycle Bin and where Windows may delete without
/// asking) is refused before the call.
pub(super) fn system_trash(path: &Path) -> Result<(), Failure> {
    if on_network_share(path) {
        return Err(Failure::Unsupported(
            "this drive has no trash: nothing was deleted".into(),
        ));
    }
    ::trash::delete(path).map_err(|e| trash_failure(&e, path))
}

/// Whether `path` is on a network share: a UNC path, or a drive letter mapped to a share
/// (Windows only; other systems have neither).
pub(super) fn on_network_share(path: &Path) -> bool {
    on_share_with(path, drive_is_remote)
}

/// [`on_network_share`], asking `remote` whether a drive letter is mapped to a share.
pub(super) fn on_share_with(path: &Path, remote: fn(u8) -> bool) -> bool {
    match path.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => remote(letter),
            _ => false,
        },
        _ => false,
    }
}

/// `GetDriveTypeW`'s answer for a drive mapped to a network share.
#[cfg(windows)]
const DRIVE_REMOTE: u32 = 4;

/// Whether the drive `letter` is mapped to a network share.
#[cfg(windows)]
fn drive_is_remote(letter: u8) -> bool {
    let root: Vec<u16> = format!("{}:\\", char::from(letter))
        .encode_utf16()
        .chain(Some(0))
        .collect();
    #[allow(unsafe_code)] // reason: a Win32 call, which the `windows` crate marks unsafe.
    // SAFETY: `root` is a NUL-terminated UTF-16 string that outlives the call, which only
    // reads it.
    let kind = unsafe {
        windows::Win32::Storage::FileSystem::GetDriveTypeW(windows::core::PCWSTR(root.as_ptr()))
    };
    kind == DRIVE_REMOTE
}

/// No drive letters outside Windows.
#[cfg(not(windows))]
fn drive_is_remote(_: u8) -> bool {
    false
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
