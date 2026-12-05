//! The size walk: the bytes under a file or folder, read from directory listings only (no file
//! is opened, nothing is hashed), **never following a symlink or a junction**. A worktree's
//! `node_modules` may hold junctions on Windows, and following one would count another folder
//! (or the same one again, or loop).
//!
//! Sizes are the files' lengths, not the space allocated to them: a hard link is counted once
//! per name (pnpm's `node_modules` are hard links into its store), a sparse or compressed file
//! at its full length. Read-only: it reads listings and nothing else.

use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};

/// Folders deeper than this below the walk's start are not entered (counted in `unreadable`):
/// a guard against a pathological tree, far below any real one.
pub const MAX_DEPTH: usize = 256;

/// A file or folder the walk kept, with its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub path: PathBuf,
    pub size: u64,
    pub folder: bool,
}

/// What a walk found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Walked {
    /// Bytes, of files only.
    pub size: u64,
    /// Files counted.
    pub files: u64,
    /// Entries that could not be read (no right, gone meanwhile, too deep): their size is not
    /// in `size`.
    pub unreadable: u64,
    /// The start and every file and folder down to `keep` levels below it of at least
    /// `keep_over` bytes, a folder after what it holds.
    pub nodes: Vec<Node>,
}

/// Whether `meta` (read without following links) is a link of any sort. On Windows a junction
/// counts: std's `is_symlink` is true for every name-surrogate reparse point, so for symbolic
/// links and junctions both, and false for a cloud placeholder, which is a real folder.
pub fn is_link(meta: &Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Walks `path`. `None` when it does not exist (or is unreadable itself). A link is size 0,
/// not followed. Nodes of `keep_over` bytes or more are kept down to `keep` levels below
/// `path` (0: `path` only).
pub fn walk(path: &Path, keep: usize, keep_over: u64) -> Option<Walked> {
    let meta = fs::symlink_metadata(path).ok()?;
    let mut out = Walked::default();
    let size = visit(path, &meta, 0, keep, keep_over, &mut out);
    out.size = size;
    Some(out)
}

fn visit(
    path: &Path,
    meta: &Metadata,
    depth: usize,
    keep: usize,
    keep_over: u64,
    out: &mut Walked,
) -> u64 {
    if is_link(meta) {
        return 0;
    }
    let size = if meta.is_dir() {
        folder_size(path, depth, keep, keep_over, out)
    } else {
        out.files += 1;
        meta.len()
    };
    if depth <= keep && size >= keep_over {
        out.nodes.push(Node {
            path: path.to_path_buf(),
            size,
            folder: meta.is_dir(),
        });
    }
    size
}

fn folder_size(path: &Path, depth: usize, keep: usize, keep_over: u64, out: &mut Walked) -> u64 {
    if depth >= MAX_DEPTH {
        out.unreadable += 1;
        return 0;
    }
    let Ok(entries) = fs::read_dir(path) else {
        out.unreadable += 1;
        return 0;
    };
    let mut size = 0u64;
    for entry in entries {
        // `DirEntry::metadata` does not follow links: on Windows it is the listing's own data.
        let Ok((child, meta)) = entry.and_then(|e| Ok((e.path(), e.metadata()?))) else {
            out.unreadable += 1;
            continue;
        };
        size = size.saturating_add(visit(&child, &meta, depth + 1, keep, keep_over, out));
    }
    size
}

/// The largest items of `nodes`, as indices into it: those of `over` bytes or more that hold
/// no other such node (the deepest, so `.papote/work/x/target` rather than the worktree around
/// it), largest first, at most `count`.
pub fn largest<'a>(nodes: impl Iterator<Item = &'a Node>, over: u64, count: usize) -> Vec<usize> {
    let big: Vec<(usize, &Node)> = nodes.enumerate().filter(|(_, n)| n.size >= over).collect();
    let mut items: Vec<(usize, &Node)> = big
        .iter()
        .copied()
        .filter(|(_, n)| {
            !big.iter()
                .any(|(_, m)| m.path != n.path && m.path.starts_with(&n.path))
        })
        .collect();
    items.sort_by(|(_, a), (_, b)| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    items.truncate(count);
    items.into_iter().map(|(i, _)| i).collect()
}

#[cfg(test)]
#[path = "walk_tests.rs"]
pub(crate) mod tests;
