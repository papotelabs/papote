//! A file a tool writes inside a workspace, from a path relative to its folder: the check that
//! it cannot land outside, whatever links lie on the way. Used by `browser.screenshot`'s
//! `saveTo` ([`crate::requests_browser_save`]); a recording's file takes the same road.

use papote_core::plugin::browser::save_path::check_relative;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The absolute file `rel` names under the workspace `folder`, for a write.
///
/// `rel` passes [`check_relative`] (relative, no `..`, an extension of `extensions`). Then the
/// nearest part of the target that exists (a link included) is canonicalised, so a symlink or
/// junction on the way is followed to where it really leads, and that must lie inside the
/// canonical `folder`. What does not exist yet is appended as plain names. The target may
/// exist already (it is replaced) but is never a folder. Nothing is created.
///
/// # Errors
/// The reason, worded for the agent: a form `check_relative` refuses, a `folder` that cannot
/// be read, a way that leads outside the workspace, or a target that is a folder.
pub(crate) fn resolve(folder: &Path, rel: &str, extensions: &[&str]) -> Result<PathBuf, String> {
    resolve_field("saveTo", folder, rel, extensions)
}

/// [`resolve`] for the parameter `field` (a recording's `path`), which the reasons name.
pub(crate) fn resolve_field(
    field: &str,
    folder: &Path,
    rel: &str,
    extensions: &[&str],
) -> Result<PathBuf, String> {
    let rel = check_relative(field, rel, extensions)?;
    let root = folder.canonicalize().map_err(|e| {
        format!(
            "the workspace folder {} cannot be read: {e}",
            folder.display()
        )
    })?;
    let outside = || {
        format!(
            "{field} leads outside the workspace folder: {}",
            rel.display()
        )
    };
    let mut existing = root.join(&rel);
    let mut tail = Vec::new();
    loop {
        match std::fs::symlink_metadata(&existing) {
            Ok(_) => break,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let name = existing.file_name().map(ToOwned::to_owned);
                match name {
                    Some(name) if existing.pop() => tail.push(name),
                    _ => return Err(outside()),
                }
            }
            Err(e) => return Err(format!("{field} {} cannot be checked: {e}", rel.display())),
        }
    }
    let mut target = existing
        .canonicalize()
        .map_err(|e| format!("{field} {} cannot be followed: {e}", rel.display()))?;
    if !target.starts_with(&root) {
        return Err(outside());
    }
    if tail.is_empty() && target.is_dir() {
        return Err(format!("{field} {} is a folder", rel.display()));
    }
    target.extend(tail.iter().rev());
    Ok(target)
}

/// Removes the entry at `path` itself, never what it leads to: a file, a link (to a file or a
/// folder, dangling or not, a junction) or an empty folder. Nothing there is done.
fn remove_entry(path: &Path) -> std::io::Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        meta => meta?,
    };
    if meta.is_dir() {
        return std::fs::remove_dir(path);
    }
    // A link to a folder and a junction are removed as a folder on Windows; elsewhere a link is
    // a file. Neither call follows the link.
    std::fs::remove_file(path).or_else(|e| std::fs::remove_dir(path).map_err(|_| e))
}

/// A new file at `path`, made with a create-new open, which follows no link at the last name:
/// what was there (a leftover, a link planted to lead the write elsewhere) is removed first,
/// which removes a link, never its target. Write a file through it, then rename it over the
/// target: a rename replaces a link at the target, it does not follow it.
pub(crate) fn fresh(path: &Path) -> std::io::Result<std::fs::File> {
    let open = || {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
    };
    for _ in 0..2 {
        match open() {
            // Windows answers a folder or a junction at the name with "access denied".
            Err(_) if std::fs::symlink_metadata(path).is_ok() => remove_entry(path)?,
            opened => return opened,
        }
    }
    open()
}

/// `target` as the workspace-relative path the answer gives, `/`-separated; `None` when it is
/// not under `folder`.
pub(crate) fn relative_text(folder: &Path, target: &Path) -> Option<String> {
    let root = folder.canonicalize().ok()?;
    let rel = target.strip_prefix(root).ok()?;
    Some(
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

#[cfg(test)]
#[path = "workspace_target_tests.rs"]
pub(crate) mod tests;
