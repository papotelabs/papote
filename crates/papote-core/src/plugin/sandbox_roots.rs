//! Resolving a grant's `files.*` roots to host folders and naming them inside the component
//! (wiki: Plugin sandbox › Names inside the component). Lexical: the core does no IO.

use super::permissions::{HostOs, root_usable_on};
use super::root_paths::{segments, variable_of, within};
use super::sandbox::{Access, GrantError, Preopen, ResolvedPaths};
use std::path::{Component, Path, PathBuf, Prefix};

/// A root resolved: its host folder, and how it is named in the component.
pub(super) struct Resolved {
    pub(super) host: PathBuf,
    name: Naming,
    /// The variable the root is written under; `None` for a literal root.
    base: Option<&'static str>,
}

enum Naming {
    /// Under a fixed prefix: `/workspace/<rest>`, `/cache/<rest>`, `/data/<rest>`.
    Fixed(String),
    /// Under `/roots/`, with this wished name (a clash adds `-2`, `-3`).
    Other(String),
}

/// Resolves a checked `files.*` entry; one under an unknown variable is unresolved.
///
/// A variable's root is its base joined with the segments as written; `check_path` already
/// refused a segment a file system would misread (a drive, a reserved character, a device
/// name, `..`), and the result must still lie inside the base, component by component. The
/// base is the person's folder, not the plugin's text; the server refuses a UNC share
/// (`\\server\proj`) as a workspace folder before it is recorded (NTLM leak, see
/// `granted_roots::is_network_path`), but a verbatim local base (`\\?\C:\…`, as a data folder
/// may come back from the OS) is still joined and checked like any other.
///
/// A literal root is the plugin's text, so it is held to more: absolute on this OS with no
/// prefix but a plain drive (`C:`; never UNC or `\\?\`). On Windows `/x` is drive-relative, so
/// a literal root needs its drive there; one that cannot be absolute on this OS at all fails
/// with [`GrantError::NotOnThisOs`].
pub(super) fn resolve(text: &str, paths: &ResolvedPaths) -> Result<Resolved, GrantError> {
    if let Some((variable, rest)) = variable_of(text) {
        let (base, prefix) = match variable {
            "${workspace}" => (paths.workspace.as_ref(), Some("/workspace")),
            "${cache}" => (Some(&paths.cache), Some("/cache")),
            "${data}" => (Some(&paths.data), Some("/data")),
            _ => (paths.home.as_ref(), None),
        };
        let base = base.ok_or(match variable {
            "${workspace}" => GrantError::NoWorkspaceFolder,
            _ => GrantError::Unresolved(variable),
        })?;
        let parts: Vec<&str> = segments(rest).collect();
        let host = parts.iter().fold(base.clone(), |p, s| p.join(s));
        if !host.is_absolute() || !host.starts_with(base) {
            return Err(GrantError::Root(text.to_owned()));
        }
        let name = match prefix {
            Some(prefix) => Naming::Fixed(
                std::iter::once(prefix)
                    .chain(parts)
                    .collect::<Vec<_>>()
                    .join("/"),
            ),
            None => Naming::Other(parts.last().map_or("home", |s| s).to_owned()),
        };
        return Ok(Resolved {
            host,
            name,
            base: Some(variable),
        });
    }
    let os = HostOs::current();
    if !root_usable_on(text, os) {
        return Err(GrantError::NotOnThisOs {
            root: text.to_owned(),
            os,
        });
    }
    let host = PathBuf::from(text);
    if !plain_absolute(&host) {
        return Err(GrantError::Root(text.to_owned()));
    }
    Ok(Resolved {
        host,
        name: Naming::Other(literal_name(text)),
        base: None,
    })
}

/// The wished `/roots/` name of a literal root: its last segment, or for a drive root
/// (`D:/`) the drive letter, lowercase and without the colon, so no guest name holds a drive.
fn literal_name(text: &str) -> String {
    let last = segments(text).last().unwrap_or("root");
    match last.strip_suffix(':') {
        Some(letter) if letter.len() == 1 && letter.chars().all(|c| c.is_ascii_alphabetic()) => {
            letter.to_ascii_lowercase()
        }
        _ => last.to_owned(),
    }
}

/// Absolute on this OS, and on Windows rooted at a plain drive (`C:\`), not a UNC share or
/// a verbatim (`\\?\`) or device path. For literal roots only.
fn plain_absolute(path: &Path) -> bool {
    let plain_prefix = match path.components().next() {
        Some(Component::Prefix(p)) => matches!(p.kind(), Prefix::Disk(_)),
        _ => true,
    };
    path.is_absolute() && plain_prefix
}

/// The resolved roots, each host folder once.
#[derive(Default)]
pub(super) struct Roots {
    list: Vec<(Resolved, Access)>,
}

impl Roots {
    /// Adds a root; one already there on the same host folder keeps the larger access.
    ///
    /// Of two roots on one folder, a fixed name (`/workspace`, `/cache`, `/data`) wins over a
    /// `/roots/` one, whichever came first: the plugin relies on the fixed name, and with
    /// `${home}/projects/app` and `${workspace}` on the same folder `/workspace` must exist.
    /// The merged root takes that root's variable too, so the cover rule of [`Self::finish`]
    /// sees it as the `${workspace}` root it is named as. Two fixed names on one folder keep
    /// the first.
    pub(super) fn add(&mut self, root: Resolved, access: Access) {
        let os = HostOs::current();
        let same =
            |r: &Resolved| within(&r.host, &root.host, os) && within(&root.host, &r.host, os);
        if let Some((kept, a)) = self.list.iter_mut().find(|(r, _)| same(r)) {
            *a = (*a).max(access);
            if matches!(root.name, Naming::Fixed(_)) && matches!(kept.name, Naming::Other(_)) {
                kept.name = root.name;
                kept.base = root.base;
            }
        } else {
            self.list.push((root, access));
        }
    }

    /// Names the roots and leaves out those another root covers.
    ///
    /// A root is covered, and not pre-opened, when it lies inside another root **written under
    /// the same variable** (or both literal) whose access is not smaller: it adds nothing, and
    /// the plugin reaches it through its parent's name (`${home}/.tool/cfg` under a
    /// read-write `${home}/.tool` is `/roots/.tool/cfg`). Decided 2026-11-15:
    /// - Only under the same variable, because then the manifest alone decides it, the same
    ///   on every machine. A root nested across variables (`${workspace}` inside a `${home}`
    ///   root, which depends on where the person keeps the workspace) keeps its own name: the
    ///   plugin relies on `/workspace`.
    /// - A nested root with **more** access (read-write inside a read-only root) stays a
    ///   pre-open of its own: it is the only way to grant that access. Both are safe to keep
    ///   apart because the runner opens each pre-open once and never again by its path, and
    ///   links inside a pre-open are resolved within that pre-open.
    pub(super) fn finish(self) -> Vec<Preopen> {
        let os = HostOs::current();
        let covered = |root: &Resolved, access: Access| {
            self.list.iter().any(|(parent, pa)| {
                parent.base == root.base
                    && !within(&parent.host, &root.host, os)
                    && within(&root.host, &parent.host, os)
                    && *pa >= access
            })
        };
        let mut out: Vec<Preopen> = Vec::new();
        for (root, access) in &self.list {
            if covered(root, *access) {
                continue;
            }
            let guest = match &root.name {
                Naming::Fixed(name) => name.clone(),
                Naming::Other(wished) => unique(&out, wished),
            };
            out.push(Preopen {
                host: root.host.clone(),
                guest,
                access: *access,
            });
        }
        out
    }
}

/// `/roots/<wished>`, or with `-2`, `-3`… when that name is taken.
fn unique(taken: &[Preopen], wished: &str) -> String {
    let free = |name: &str| !taken.iter().any(|p| p.guest == name);
    let first = format!("/roots/{wished}");
    if free(&first) {
        return first;
    }
    (2u32..)
        .map(|n| format!("/roots/{wished}-{n}"))
        .find(|n| free(n))
        .unwrap_or(first)
}
