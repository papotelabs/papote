//! The files Files' own search looks in: a walk of a folder of the workspace, the `exclude`
//! globs and `.gitignore` applied (decision 12), `.git` never entered, links not followed.

use crate::ignore::{Gitignores, Rule, path_glob_match};
use crate::limits::Limits;
use crate::workspace::{Workspace, refuse_git};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// What a walk found and what it skipped.
#[derive(Default)]
pub struct Walked {
    /// Relative to the workspace, sorted.
    pub files: Vec<(String, PathBuf)>,
    /// Entries skipped by `exclude`, a folder with a trailing `/`.
    pub excluded: Vec<String>,
    /// Entries skipped by a `.gitignore`.
    pub gitignored: usize,
    /// The walk stopped at its deadline: `files` holds what was found until then.
    pub partial: bool,
}

struct Walker<'a> {
    ws: &'a Workspace,
    exclude: Vec<Rule>,
    gitignore: bool,
    glob: Option<&'a str>,
    ignores: Gitignores,
    out: Walked,
    until: Option<Instant>,
    each: &'a mut dyn FnMut(&str, &Path),
}

/// Walks `dir` (relative to the workspace, empty for all of it), keeping the files that
/// `glob` matches when one is given: a file's name at any depth for a glob without a `/`, its
/// path relative to the workspace otherwise ([`path_glob_match`]). At `until` the walk stops,
/// `partial` set: a handler has 15 s in all (wiki: Plugin runtime).
pub fn walk(ws: &Workspace, limits: &Limits, dir: &str, glob: Option<&str>, until: Option<Instant>) -> Walked {
    let mut files = Vec::new();
    let mut out = walk_each(ws, limits, dir, glob, until, &mut |rel, abs| files.push((rel.to_owned(), abs.to_path_buf())));
    files.sort();
    out.files = files;
    out
}

/// As [`walk`], but calls `each(relative path, absolute path)` for each file as the walk finds
/// it, in walk order, instead of collecting them: what `each` did is kept when the walk is cut at
/// `until`. The `files` of the answer stay empty.
pub fn walk_each(ws: &Workspace, limits: &Limits, dir: &str, glob: Option<&str>, until: Option<Instant>, each: &mut dyn FnMut(&str, &Path)) -> Walked {
    let mut w = Walker {
        ws,
        exclude: limits.exclude.iter().filter_map(|e| Rule::parse(e)).collect(),
        gitignore: limits.respect_gitignore,
        glob,
        ignores: Gitignores::default(),
        out: Walked::default(),
        until,
        each,
    };
    if w.gitignore {
        // The scope's own `.gitignore` and that of every folder above it, as `tree.list` and rg
        // read them; `visit` loads those of the folders below.
        let mut base = String::new();
        w.load(&base);
        for seg in dir.split('/').filter(|s| !s.is_empty()) {
            base = if base.is_empty() { seg.to_owned() } else { format!("{base}/{seg}") };
            w.load(&base);
        }
    }
    let start = if dir.is_empty() { ws.root.clone() } else { ws.root.join(dir) };
    w.visit(&start, dir);
    w.out
}

impl Walker<'_> {
    fn load(&mut self, base: &str) {
        self.ignores.load(&self.ws.root, base);
    }

    /// The entries of a folder in file-name order, or none when it cannot be listed.
    ///
    /// `read_dir` has no order: sorted here so `excluded` (never sorted again) comes in the same
    /// order on every disk. `files` is sorted again by whole path in `walk`, which is not the
    /// walk's order (`a-b/x` before `a/x`).
    fn sorted_entries(dir: &Path, rel_dir: &str) -> Option<Vec<std::fs::DirEntry>> {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("files: could not list {rel_dir:?}: {e}");
                return None;
            }
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        Some(entries)
    }

    /// Whether the walk leaves `rel` out, counting it as excluded or gitignored.
    fn skipped(&mut self, rel: &str, is_dir: bool) -> bool {
        // `exclude` is relative to the workspace whatever the scope, as in the tree and for rg.
        if self.exclude.iter().any(|r| r.hits(rel, is_dir)) {
            self.out.excluded.push(if is_dir { format!("{rel}/") } else { rel.to_owned() });
            return true;
        }
        if self.gitignore && self.ignores.ignores(rel, is_dir) {
            self.out.gitignored += 1;
            return true;
        }
        false
    }

    /// Whether the walk must stop: it was cut before, or `until` has passed (then it is marked cut).
    fn out_of_time(&mut self) -> bool {
        if self.out.partial || self.until.is_some_and(|t| Instant::now() >= t) {
            self.out.partial = true;
            return true;
        }
        false
    }

    /// The path relative to the workspace and whether it is a folder, for an entry the walk looks
    /// at: not `.git` under any spelling (as `refuse_git` counts them), not a symlink.
    fn candidate(entry: &std::fs::DirEntry, rel_dir: &str) -> Option<(String, bool)> {
        let name = entry.file_name().to_string_lossy().into_owned();
        refuse_git(&name).ok()?;
        let kind = entry.file_type().ok()?;
        if kind.is_symlink() {
            return None;
        }
        let rel = if rel_dir.is_empty() { name } else { format!("{rel_dir}/{name}") };
        Some((rel, kind.is_dir()))
    }

    fn visit(&mut self, dir: &Path, rel_dir: &str) {
        let Some(entries) = Self::sorted_entries(dir, rel_dir) else {
            return;
        };
        for entry in entries {
            if self.out_of_time() {
                return;
            }
            let Some((rel, is_dir)) = Self::candidate(&entry, rel_dir) else {
                continue;
            };
            if self.skipped(&rel, is_dir) {
                continue;
            }
            if is_dir {
                self.enter(&entry.path(), &rel);
            } else if self.glob.is_none_or(|g| path_glob_match(g, &rel)) {
                (self.each)(&rel, &entry.path());
            }
        }
    }

    /// Walks a folder, with its own `.gitignore` in force while inside it.
    fn enter(&mut self, dir: &Path, rel: &str) {
        let pushed = self.ignores.depth();
        if self.gitignore {
            self.load(rel);
        }
        self.visit(dir, rel);
        self.ignores.truncate(pushed);
    }
}
