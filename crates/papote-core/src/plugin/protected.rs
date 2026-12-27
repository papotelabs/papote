//! Papote's own files in a workspace's folder that no plugin's `files.write` grant covers
//! (wiki: Plugin grants › Plugin source folders): the plugin sources (`.papote/plugin`), the
//! workspace's instructions (`.papote/instructions.md`) and its agent files (`.papote/agents`).
//! A grant on `${workspace}` writes the rest of the folder, never these: whoever can write a
//! plugin's source or an agent's instructions changes what runs as the person, or what the
//! agents are told, without any card.
//!
//! A pre-open cannot leave a sub-folder out, so the start configuration carries these paths
//! ([`StartConfig::protected`](super::sandbox::StartConfig::protected)) and the runner refuses
//! every write that reaches one ([`blocks`]), in the wrapped `wasi:filesystem` and in its own
//! trash and run folders. Lexical, like the rest of the grant code; the runner's walk that
//! refuses links inside a writable pre-open keeps a link from leading in.

use super::permissions::HostOs;
use super::root_paths::within;
use std::path::{Path, PathBuf};

/// The protected entries, relative to the workspace's folder, `/`-separated.
pub const PROTECTED: [&str; 3] = [
    ".papote/plugin",
    ".papote/instructions.md",
    ".papote/agents",
];

/// The protected paths of the workspace whose folder is `workspace` (resolved, absolute); none
/// when the workspace has no folder.
pub fn protected_paths(workspace: Option<&Path>) -> Vec<PathBuf> {
    workspace
        .map(|root| {
            PROTECTED
                .iter()
                .map(|rel| rel.split('/').fold(root.to_owned(), |p, part| p.join(part)))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a write to `target` reaches one of the `protected` paths: `target` is one, or lies
/// inside one. With `destructive` (a removal, a move, a trash: what takes a folder with what is
/// in it) a `target` that contains one counts too (`.papote` itself).
pub fn blocks(protected: &[PathBuf], target: &Path, destructive: bool) -> bool {
    let os = HostOs::current();
    protected
        .iter()
        .any(|p| within(target, p, os) || (destructive && within(p, target, os)))
}

#[cfg(test)]
#[path = "protected_tests.rs"]
mod tests;
