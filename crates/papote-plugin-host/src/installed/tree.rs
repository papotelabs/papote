//! Folder trees of installed versions: their checksum, a copy, the read-only mark and removal.
//! All blocking.
//!
//! A package tree holds only folders and regular files: a link (symbolic, or a Windows
//! junction) is refused, so nothing in a version folder leads outside it.

use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Every regular file under `root`, as `/`-separated paths relative to it, sorted. A link, or
/// a path that is not UTF-8, is an error.
pub(crate) fn files(root: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(rel) = pending.pop() {
        for item in fs::read_dir(root.join(&rel))? {
            let item = item?;
            let kind = item.file_type()?;
            let name = item.file_name();
            let name = name.to_str().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "a file name is not UTF-8")
            })?;
            let path = rel.join(name);
            if kind.is_symlink() || is_reparse_point(&item.path())? {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} is a link: a plugin package holds none", path.display()),
                ));
            }
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                out.push(slashed(&path));
            }
        }
    }
    out.sort();
    Ok(out)
}

fn slashed(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

/// Whether `path` is a Windows reparse point (a junction is not reported as a symlink).
#[cfg(windows)]
pub(crate) fn is_reparse_point(path: &Path) -> io::Result<bool> {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    Ok(fs::symlink_metadata(path)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

#[cfg(not(windows))]
pub(crate) fn is_reparse_point(_: &Path) -> io::Result<bool> {
    Ok(false)
}

/// The SHA-256 of the tree under `root`, lowercase hex: over each regular file in the order of
/// [`files`], its relative path, a NUL, its length as 8 bytes little-endian, then its bytes.
/// The same tree gives the same sum on every OS; a renamed, added or changed file changes it.
pub(crate) fn tree_sha256(root: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    for file in files(root)? {
        let bytes = fs::read(root.join(&file))?;
        hash.update(file.as_bytes());
        hash.update([0]);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
    }
    Ok(crate::files::hex(&hash.finalize()))
}

/// Copies the tree under `from` into `to`, which must not exist yet.
pub(crate) fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for file in files(from)? {
        let target = to.join(&file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from.join(&file), &target)?;
        set_writable(&target, true)?;
    }
    Ok(())
}

/// Marks every file under `root` read-only: a version folder is never edited in place. Folders
/// are left writable, so the version can still be removed as a whole.
pub(crate) fn mark_read_only(root: &Path) -> io::Result<()> {
    for file in files(root)? {
        set_writable(&root.join(file), false)?;
    }
    Ok(())
}

/// Clears the read-only mark of every file under `root` (a package put back where it was).
pub(crate) fn mark_writable(root: &Path) -> io::Result<()> {
    for file in files(root)? {
        set_writable(&root.join(file), true)?;
    }
    Ok(())
}

/// Sets or clears the read-only mark of one file.
pub(crate) fn set_writable(path: &Path, writable: bool) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = permissions.mode();
        permissions.set_mode(if writable {
            mode | 0o200
        } else {
            mode & !0o222
        });
    }
    #[cfg(not(unix))]
    permissions.set_readonly(!writable);
    fs::set_permissions(path, permissions)
}

/// Removes `dir` and everything under it, read-only files included, trying again for a second
/// (a process just stopped may hold a file a few milliseconds on Windows). A missing folder is
/// removed already. When `dir` is itself a link (symbolic, or a Windows junction), only the link
/// goes: the read-only pass never walks through it to the files it points to.
pub(crate) fn remove_tree(dir: &Path) -> io::Result<()> {
    let mut last = Ok(());
    for _ in 0..20 {
        let Ok(meta) = fs::symlink_metadata(dir) else {
            return Ok(());
        };
        // A link, or what cannot be told one: removed as it is, by `remove_dir_all`, which never
        // follows a link.
        let link = meta.file_type().is_symlink() || is_reparse_point(dir).unwrap_or(true);
        if !link && let Ok(list) = files(dir) {
            for file in list {
                let _ = set_writable(&dir.join(file), true);
            }
        }
        last = fs::remove_dir_all(dir);
        match &last {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    last
}
