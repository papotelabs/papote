//! Creates a missing `files.write` folder under `${workspace}` before the pre-opens are checked.
//!
//! A plugin that keeps its files in the workspace (`${workspace}/.papote/dashboard`) cannot
//! create the folder itself: the component only sees folders that exist at start. So the runner
//! makes it, under three limits:
//! - only a **read-write** grant whose guest name is below `/workspace` (a `${home}` root, an
//!   absolute path, a read-only grant: never created);
//! - only **inside the workspace folder**, which must already exist: the folder is created one
//!   level at a time from it, each level checked with `symlink_metadata`, and a link, symbolic
//!   or junction, at any level stops the start rather than being followed;
//! - the workspace folder itself is the person's choice and is never created.
//!
//! The host path is not trusted alone: the workspace folder is derived from the guest name
//! (`/workspace/a/b` is `<workspace>/a/b`), and the two must agree.

use std::path::{Component, Path, PathBuf};

use anyhow::Context;
use papote_core::plugin::sandbox::{Access, Preopen};

/// Creates the folder of `p` when it is a missing read-write root below the workspace folder.
/// Does nothing for any other pre-open, and for a folder that already exists (what is there is
/// judged by the checks that follow). Blocking.
pub fn ensure(p: &Preopen) -> anyhow::Result<()> {
    let Some(rest) = p.guest.strip_prefix("/workspace/") else {
        return Ok(());
    };
    let names: Vec<&str> = rest.split('/').collect();
    if p.host.exists() {
        return refuse_links_out(p, &names);
    }
    if p.access != Access::ReadWrite {
        return Ok(());
    }
    let Some(workspace) = workspace_of(&p.host, &names) else {
        anyhow::bail!(
            "the folder granted as {} is not under the workspace folder: {}",
            p.guest,
            p.host.display()
        );
    };
    let workspace = match std::fs::canonicalize(&workspace) {
        Ok(w) if w.is_dir() => w,
        // No workspace folder: the plain "does not exist" refusal follows.
        _ => return Ok(()),
    };
    let made = create_below(&workspace, &names)
        .with_context(|| format!("cannot create the folder granted as {}", p.guest))?;
    if !made.starts_with(&workspace) {
        anyhow::bail!(
            "the folder granted as {} resolves outside the workspace folder",
            p.guest
        );
    }
    Ok(())
}

/// For an existing grant below `/workspace`, reads every level from the workspace folder down
/// without following links: a link (symbolic, junction, reparse point) at any level that
/// resolves outside the workspace folder fails the start. A link that stays inside it is fine.
/// A host path that does not match the guest name is left to the checks that follow.
fn refuse_links_out(p: &Preopen, names: &[&str]) -> anyhow::Result<()> {
    let Some(workspace) = workspace_of(&p.host, names) else {
        return Ok(());
    };
    let Ok(workspace) = std::fs::canonicalize(&workspace) else {
        return Ok(());
    };
    let mut current = workspace.clone();
    for name in names {
        let mut parts = Path::new(name).components();
        if !matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        ) {
            anyhow::bail!("{name:?} is not a plain folder name");
        }
        current.push(name);
        let meta = match std::fs::symlink_metadata(&current) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e).with_context(|| format!("reading {}", current.display())),
        };
        if !is_link(&meta) {
            continue;
        }
        let real = std::fs::canonicalize(&current)
            .with_context(|| format!("resolving {}", current.display()))?;
        if !real.starts_with(&workspace) {
            anyhow::bail!(
                "the folder granted as {} is reached through {}, a link that leads outside the \
                 workspace folder: not followed",
                p.guest,
                current.display()
            );
        }
    }
    Ok(())
}

/// The workspace folder: `host` without its last `names.len()` levels, when it ends with
/// exactly those names.
fn workspace_of(host: &Path, names: &[&str]) -> Option<PathBuf> {
    let mut up = host;
    for name in names.iter().rev() {
        let last = up.file_name()?;
        if !same_name(last, name) {
            return None;
        }
        up = up.parent()?;
    }
    Some(up.to_path_buf())
}

fn same_name(on_disk: &std::ffi::OsStr, name: &str) -> bool {
    on_disk.to_string_lossy().eq_ignore_ascii_case(name)
}

/// Creates `names` one level at a time below `base`, returning the resolved last folder.
/// A name that is not a plain one, an existing level that is a link or not a folder, or a level
/// that turns into a link once created, is an error: nothing is followed out.
fn create_below(base: &Path, names: &[&str]) -> anyhow::Result<PathBuf> {
    let mut current = base.to_path_buf();
    for name in names {
        let mut parts = Path::new(name).components();
        let plain = matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        );
        if !plain {
            anyhow::bail!("{name:?} is not a plain folder name");
        }
        current.push(name);
        match std::fs::symlink_metadata(&current) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&current)
                    .with_context(|| format!("creating {}", current.display()))?;
            }
            Err(e) => return Err(e).with_context(|| format!("reading {}", current.display())),
        }
        // Checked after the create too: a level swapped for a link in between is caught.
        let meta = std::fs::symlink_metadata(&current)
            .with_context(|| format!("reading {}", current.display()))?;
        if is_link(&meta) {
            anyhow::bail!("{} is a link: not followed", current.display());
        }
        if !meta.is_dir() {
            anyhow::bail!("{} is not a folder", current.display());
        }
    }
    std::fs::canonicalize(&current).with_context(|| format!("resolving {}", current.display()))
}

/// A symbolic link, or on Windows any reparse point (a junction included).
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

#[cfg(test)]
pub(crate) mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn grant(host: PathBuf, guest: &str, access: Access) -> Preopen {
        Preopen {
            host,
            guest: guest.into(),
            access,
        }
    }

    #[cfg(windows)]
    pub(crate) fn link_dir(link: &Path, target: &Path) {
        use papote_process::{Limits, Spec};
        let spec = Spec::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target);
        let limits = Limits {
            timeout: std::time::Duration::from_secs(30),
            max_output: 4096,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let done = runtime
            .block_on(papote_process::run(&spec, limits))
            .unwrap();
        assert!(done.status.is_some_and(|s| s.success()), "mklink /J failed");
    }

    #[cfg(unix)]
    pub(crate) fn link_dir(link: &Path, target: &Path) {
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    #[test]
    fn a_missing_write_folder_in_the_workspace_is_created() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let host = ws.join(".papote").join("dashboard");
        ensure(&grant(
            host.clone(),
            "/workspace/.papote/dashboard",
            Access::ReadWrite,
        ))
        .unwrap();
        assert!(host.is_dir());
    }

    #[test]
    fn a_read_only_grant_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let host = ws.join("out");
        ensure(&grant(host.clone(), "/workspace/out", Access::Read)).unwrap();
        assert!(!host.exists());
    }

    #[test]
    fn roots_outside_the_workspace_are_never_created() {
        let dir = tempfile::tempdir().unwrap();
        for guest in ["/roots/home", "/roots/x", "/data/x", "/cache/x"] {
            let host = dir.path().join("elsewhere").join(guest.replace('/', "_"));
            ensure(&grant(host.clone(), guest, Access::ReadWrite)).unwrap();
            assert!(!host.exists(), "{guest}");
        }
    }

    #[test]
    fn the_workspace_folder_itself_is_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        ensure(&grant(ws.join("a"), "/workspace/a", Access::ReadWrite)).unwrap();
        assert!(!ws.exists());
        ensure(&grant(ws.clone(), "/workspace", Access::ReadWrite)).unwrap();
        assert!(!ws.exists());
    }

    /// A grant path that climbs out with `..` is not made, wherever the host path points.
    #[test]
    fn a_dotdot_grant_is_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let escaped = dir.path().join("escaped");
        let host = ws.join("..").join("escaped");
        let err = ensure(&grant(host, "/workspace/../escaped", Access::ReadWrite));
        assert!(err.is_err());
        assert!(!escaped.exists());
    }

    /// A junction (a symlink on Unix) inside the workspace is not followed to create below it.
    #[test]
    fn a_link_out_of_the_workspace_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        link_dir(&ws.join(".papote"), &outside);
        let host = ws.join(".papote").join("dashboard");
        let err = ensure(&grant(
            host,
            "/workspace/.papote/dashboard",
            Access::ReadWrite,
        ));
        assert!(err.is_err());
        assert!(!outside.join("dashboard").exists());
    }

    /// A link in a middle component of an existing narrow grant, for either access.
    #[test]
    fn a_link_in_a_middle_level_of_an_existing_grant_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(outside.join("b")).unwrap();
        link_dir(&ws.join("a"), &outside);
        for access in [Access::Read, Access::ReadWrite] {
            let err = ensure(&grant(ws.join("a").join("b"), "/workspace/a/b", access));
            assert!(err.is_err(), "{access:?}");
        }
    }

    /// A link that stays inside the workspace folder, and a plain existing path, pass.
    #[test]
    fn an_inner_link_and_a_plain_existing_grant_pass() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(ws.join("real").join("b")).unwrap();
        std::fs::create_dir_all(ws.join("plain").join("b")).unwrap();
        link_dir(&ws.join("a"), &ws.join("real"));
        let linked = grant(ws.join("a").join("b"), "/workspace/a/b", Access::Read);
        ensure(&linked).unwrap();
        let plain = grant(
            ws.join("plain").join("b"),
            "/workspace/plain/b",
            Access::Read,
        );
        ensure(&plain).unwrap();
    }

    #[test]
    fn a_host_path_not_matching_the_guest_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let host = dir.path().join("ws").join("other");
        let err = ensure(&grant(host.clone(), "/workspace/a/b", Access::ReadWrite));
        assert!(err.is_err());
        assert!(!host.exists());
    }
}
