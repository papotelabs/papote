//! Refuses a start whose granted folder is reached through a link the plugin could have made.
//!
//! A granted folder may lie inside another, read-write one (the core keeps a root nested across
//! variables as a pre-open of its own: `${workspace}` inside a read-write `${home}/projects`).
//! The component can then rename the inner folder and, on Unix, put a link in its place
//! (`acme -> ../.ssh`). Within one runner's life that changes nothing, since a pre-open is never
//! opened again by its path; but at the next start (idle stop, **Reload**, a restart) the runner
//! opens the granted folders by path, and the inner grant would name the link's target. The
//! identity checks of [`crate::preopen`] compare the folder opened with itself, so they would
//! pass.
//!
//! So before the folders are opened, every level of every granted folder's host path is read
//! without following links; a level that is a link (on Windows any reparse point, a junction
//! included, as [`crate::workspace_folders`] judges it) whose parent folder lies, once
//! resolved, inside a read-write granted folder fails the start. A link above every read-write
//! grant is the person's own and is followed as before.

use std::path::{Path, PathBuf};

use anyhow::Context;
use papote_core::plugin::sandbox::{Access, Preopen};

use crate::workspace_folders::is_link;

/// Fails when a granted folder is reached through a link inside a read-write granted folder,
/// naming both. Blocking; every granted folder must exist (checked before).
pub fn refuse_links_in_writable(preopens: &[Preopen]) -> anyhow::Result<()> {
    let writable = preopens
        .iter()
        .filter(|p| p.access == Access::ReadWrite)
        .map(|p| Ok((canonical(&p.host)?, p)))
        .collect::<anyhow::Result<Vec<(PathBuf, &Preopen)>>>()?;
    if writable.is_empty() {
        return Ok(());
    }
    for p in preopens {
        for level in p.host.ancestors() {
            let meta = std::fs::symlink_metadata(level)
                .with_context(|| format!("reading {}", level.display()))?;
            if !is_link(&meta) {
                continue;
            }
            let Some(parent) = level.parent() else {
                continue;
            };
            let parent = canonical(parent)?;
            if let Some((_, outer)) = writable.iter().find(|(real, _)| parent.starts_with(real)) {
                anyhow::bail!(
                    "the folder granted as {} ({}) is reached through {}, a link inside the \
                     folder granted as {}, which the plugin can write: replace the link with \
                     the folder itself, or grant the folder it points to",
                    p.guest,
                    p.host.display(),
                    level.display(),
                    outer.guest
                );
            }
        }
    }
    Ok(())
}

fn canonical(path: &Path) -> anyhow::Result<PathBuf> {
    std::fs::canonicalize(path).with_context(|| format!("resolving {}", path.display()))
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::workspace_folders::tests::link_dir;

    fn grant(host: PathBuf, guest: &str, access: Access) -> Preopen {
        Preopen {
            host,
            guest: guest.into(),
            access,
        }
    }

    /// `projects` read-write, `projects/acme` granted on its own as `/workspace`.
    fn nested(dir: &Path) -> Vec<Preopen> {
        vec![
            grant(dir.join("projects"), "/roots/projects", Access::ReadWrite),
            grant(
                dir.join("projects").join("acme"),
                "/workspace",
                Access::Read,
            ),
        ]
    }

    #[test]
    fn a_real_nested_folder_starts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("projects").join("acme")).unwrap();
        refuse_links_in_writable(&nested(dir.path())).unwrap();
    }

    /// The plugin renamed `acme` and left a link to another folder in its place.
    #[test]
    fn a_link_inside_a_writable_grant_fails_the_start_naming_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("projects")).unwrap();
        std::fs::create_dir_all(dir.path().join(".ssh")).unwrap();
        link_dir(
            &dir.path().join("projects").join("acme"),
            &dir.path().join(".ssh"),
        );
        let err = refuse_links_in_writable(&nested(dir.path()))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("/workspace") && err.contains("/roots/projects") && err.contains("link"),
            "{err}"
        );
    }

    /// A link on a level between the two grants, not only at the last one.
    #[test]
    fn a_link_on_the_way_fails_the_start() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("projects")).unwrap();
        std::fs::create_dir_all(dir.path().join("elsewhere").join("acme")).unwrap();
        link_dir(
            &dir.path().join("projects").join("team"),
            &dir.path().join("elsewhere"),
        );
        let grants = vec![
            grant(
                dir.path().join("projects"),
                "/roots/projects",
                Access::ReadWrite,
            ),
            grant(
                dir.path().join("projects").join("team").join("acme"),
                "/workspace",
                Access::ReadWrite,
            ),
        ];
        let err = refuse_links_in_writable(&grants).unwrap_err().to_string();
        assert!(err.contains("/workspace"), "{err}");
    }

    /// A link the person made above every writable grant is followed as before; so is a link
    /// inside a folder the plugin may only read.
    #[test]
    fn links_outside_writable_grants_are_followed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("real").join("acme")).unwrap();
        link_dir(&dir.path().join("linked"), &dir.path().join("real"));
        let above = vec![
            grant(
                dir.path().join("linked"),
                "/roots/linked",
                Access::ReadWrite,
            ),
            grant(
                dir.path().join("linked").join("acme"),
                "/workspace",
                Access::Read,
            ),
        ];
        refuse_links_in_writable(&above).unwrap();
        let read_only = vec![
            grant(dir.path().join("linked"), "/roots/linked", Access::Read),
            grant(
                dir.path().join("linked").join("acme"),
                "/workspace",
                Access::Read,
            ),
            grant(dir.path().join("other"), "/data", Access::ReadWrite),
        ];
        std::fs::create_dir_all(dir.path().join("other")).unwrap();
        refuse_links_in_writable(&read_only).unwrap();
    }
}
