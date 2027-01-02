//! Whether a workspace's folder is a Git repository, as the Git plugin sees it, for the `git`
//! condition of the instructions ([`papote_core::conditions::Condition::Git`]). Read at every
//! step, so a look at the disk: no process, at most one small file read.
//!
//! The Git plugin opens the repository whose top is the workspace's folder and whose git
//! directory lies inside it (`plugins/git/backend/src/git.rs`, `open_repo`): a workspace that is
//! a subfolder of a repository is refused there ("the repository's top is outside this
//! workspace's folder"), and so is a `.git` file that points outside the folder (a linked
//! worktree of a repository elsewhere, a submodule, a `--separate-git-dir` checkout). The same
//! folders count here, so a rule written "in a Git repository" is written where Git's tools
//! work.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Most bytes of a `.git` file read: a `gitdir:` line is one path.
const DOT_GIT_FILE_MAX: u64 = 4 * 1024;

/// Whether `folder` is the top of a Git repository whose git directory is inside it: `.git` is
/// a folder there (not a link), or a file whose `gitdir:` leads inside `folder`. Blocking.
pub fn is_repository_top(folder: &Path) -> bool {
    let dot_git = folder.join(".git");
    let Ok(meta) = std::fs::symlink_metadata(&dot_git) else {
        return false;
    };
    if meta.is_dir() {
        return true;
    }
    if !meta.is_file() {
        return false;
    }
    let Some(git_dir) = read_gitdir(&dot_git) else {
        return false;
    };
    let git_dir = if git_dir.is_absolute() {
        git_dir
    } else {
        folder.join(git_dir)
    };
    inside(&normal(&git_dir), &normal(folder))
}

/// The path of a `.git` file's `gitdir:` line, read from its first [`DOT_GIT_FILE_MAX`] bytes.
fn read_gitdir(file: &Path) -> Option<PathBuf> {
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(DOT_GIT_FILE_MAX)
        .read_to_string(&mut text)
        .ok()?;
    let line = text.lines().next()?.trim();
    let path = line.strip_prefix("gitdir:")?.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// `path` with its `.` and `..` resolved by hand, never through the disk (a link is not
/// followed: a look, not a walk).
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Whether `path` is `folder` or lies under it. On Windows, where a path's case does not
/// matter, compared without regard to it, and with either separator.
fn inside(path: &Path, folder: &Path) -> bool {
    let key = |p: &Path| {
        let text = p.to_string_lossy().replace('\\', "/");
        let text = text.trim_end_matches('/').to_owned();
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    let (path, folder) = (key(path), key(folder));
    path == folder || path.starts_with(&format!("{folder}/"))
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_folder_holding_a_git_folder_is_a_repository() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_repository_top(dir.path()), "none");
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        assert!(is_repository_top(dir.path()));
    }

    /// A worktree's `.git` is a file naming its git directory: a repository here when that
    /// directory is inside the folder, as the Git plugin reads it.
    #[test]
    fn a_worktree_counts_when_its_git_directory_is_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let tree = ws.join("work").join("w");
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::create_dir_all(ws.join(".git").join("worktrees").join("w")).unwrap();
        // The worktree as its own folder: its git directory is its main checkout's, outside.
        std::fs::write(tree.join(".git"), "gitdir: ../../.git/worktrees/w\n").unwrap();
        assert!(
            !is_repository_top(&tree),
            "a linked worktree of a repository elsewhere"
        );
        // A folder whose `.git` file leads inside it, relative or absolute.
        let inner = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(inner.path().join("data")).unwrap();
        std::fs::write(inner.path().join(".git"), "gitdir: ./data\r\n").unwrap();
        assert!(is_repository_top(inner.path()));
        let absolute = format!("gitdir: {}\n", inner.path().join("data").display());
        std::fs::write(inner.path().join(".git"), absolute).unwrap();
        assert!(is_repository_top(inner.path()));
        let escaping = "gitdir: data/../../elsewhere/.git\n";
        std::fs::write(inner.path().join(".git"), escaping).unwrap();
        assert!(!is_repository_top(inner.path()));
        std::fs::write(inner.path().join(".git"), "not a gitdir line\n").unwrap();
        assert!(!is_repository_top(inner.path()));
    }

    /// The Git plugin refuses a workspace inside a repository (its top is outside the folder):
    /// so does this check.
    #[test]
    fn a_subfolder_of_a_repository_is_not_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let sub = dir.path().join("pkg");
        std::fs::create_dir(&sub).unwrap();
        assert!(is_repository_top(dir.path()));
        assert!(!is_repository_top(&sub));
    }

    #[test]
    fn paths_compare_by_their_parts() {
        let base = Path::new("/a/b");
        assert!(inside(&normal(Path::new("/a/b/./c/../.git")), base));
        assert!(
            !inside(Path::new("/a/bc/.git"), base),
            "a sibling sharing a prefix"
        );
        assert!(inside(base, base));
    }
}
