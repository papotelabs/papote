//! The folders a plugin's file selector may show (wiki: File selector › How a plugin's call is
//! limited to its grants), and the lexical check of a requested path against them.
//!
//! **One rule with the runner:** the roots come from the same resolution as the runner's
//! pre-opens ([`super::sandbox::start_config`]), keeping the `files.read` and `files.write`
//! roots and leaving out `files.cache` and `${data}` (the plugin's own scratch folders, not the
//! person's files). A grant the runner would refuse (a root reaching Papote's own data) gives
//! no roots either. Lexical, like the rest of the grant code: the server does the IO (the walk
//! that refuses links, the read) after [`place`] said which root holds the path.

use super::added::PluginGrant;
use super::permissions::HostOs;
use super::root_paths::within;
use super::sandbox::{Access, GrantError, StartInputs, file_preopens};
use std::path::{Component, Path, PathBuf};

/// Longest path a selector call takes, in bytes.
pub const MAX_REQUESTED_PATH: usize = 4096;

/// A folder of the plugin's grant, as the selector offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantedRoot {
    /// The host folder, absolute, as the grant resolves it (not canonicalised).
    pub path: PathBuf,
    /// What the plugin may do there.
    pub access: Access,
}

/// The selector's roots of `grant`: its `files.read` and `files.write` roots, resolved,
/// merged and refused exactly as the runner's pre-opens are.
pub fn granted_roots(
    grant: &PluginGrant,
    inputs: &StartInputs,
) -> Result<Vec<GrantedRoot>, GrantError> {
    let files = &grant.permissions.files;
    let lists = [
        (&files.read, Access::Read),
        (&files.write, Access::ReadWrite),
    ];
    Ok(file_preopens(&lists, false, inputs)?
        .into_iter()
        .map(|p| GrantedRoot {
            path: p.host,
            access: p.access,
        })
        .collect())
}

/// Why a requested path is refused before anything is read (`-32602`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathRefusal {
    /// Over [`MAX_REQUESTED_PATH`] bytes.
    #[error("the path is over {MAX_REQUESTED_PATH} bytes")]
    TooLong,
    /// It holds a NUL.
    #[error("the path holds a NUL character")]
    Nul,
    /// It starts with two separators (`\\host\share`, `//host/share`, `\\?\UNC\…`): Windows
    /// would open a connection to the host, leaking the person's NTLM credentials.
    #[error("network (UNC) paths are not accepted: a path must not start with two slashes")]
    Network,
    /// It has a `..` segment: refused, never collapsed.
    #[error("the path has a '..' segment")]
    DotDot,
    /// It is not absolute on this OS.
    #[error("the path is not absolute")]
    NotAbsolute,
}

/// Whether `text` begins with two separators in any mix (`\\`, `//`, `\/`, `/\`): a UNC share,
/// a verbatim (`\\?\`) or device (`\\.\`) path, which Windows resolves over the network.
///
/// Textual, so it runs before any file system call and on any OS (the NTLM leak is the
/// reason; `//x` is refused on Unix too, for one rule). Leading whitespace is skipped, as a
/// caller may trim it afterwards.
pub fn is_network_path(text: &str) -> bool {
    let mut chars = text.trim_start().chars();
    matches!(
        (chars.next(), chars.next()),
        (Some('/' | '\\'), Some('/' | '\\'))
    )
}

/// `text` as a path to list or check: absolute, at most [`MAX_REQUESTED_PATH`] bytes, no NUL,
/// not a network path ([`is_network_path`]), no `..` segment (`/` and `\` both separate
/// segments, so `a\..` is refused on any OS).
pub fn check_requested(text: &str) -> Result<PathBuf, PathRefusal> {
    if text.len() > MAX_REQUESTED_PATH {
        return Err(PathRefusal::TooLong);
    }
    if text.contains('\0') {
        return Err(PathRefusal::Nul);
    }
    if is_network_path(text) {
        return Err(PathRefusal::Network);
    }
    if text.split(['/', '\\']).any(|s| s == "..") {
        return Err(PathRefusal::DotDot);
    }
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(PathRefusal::NotAbsolute);
    }
    Ok(path)
}

/// Where a path lies among the roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed<'a> {
    /// The innermost root holding it: the one a walk for links starts from.
    pub root: &'a GrantedRoot,
    /// The largest access of the roots holding it (a read-write root nested in a read-only one
    /// grants writing inside it).
    pub access: Access,
}

/// The root holding `path`, folder by folder, regardless of letter case on Windows
/// ([`within`]); `None` when it lies outside all of them. A path with a `..` component is
/// never inside (callers refuse it before, [`check_requested`]).
pub fn place<'a>(roots: &'a [GrantedRoot], path: &Path) -> Option<Placed<'a>> {
    if path.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let os = HostOs::current();
    let holding: Vec<&GrantedRoot> = roots.iter().filter(|r| within(path, &r.path, os)).collect();
    let root = holding.iter().max_by_key(|r| r.path.components().count())?;
    let access = holding.iter().map(|r| r.access).max()?;
    Some(Placed { root, access })
}
