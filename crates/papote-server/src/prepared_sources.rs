//! What Papote knows for `papote.*` and `env.*` when a prepared conversation is rendered: the
//! workspace, its folder, the Git branch of that folder, the local date and time, and the server
//! process's environment. Each is read only when the template names it.

use jiff::Zoned;
use std::path::{Path, PathBuf};

/// The branch `folder` is on: found by reading `.git/HEAD` in `folder` or the nearest parent that
/// has a `.git` (a folder, or the file a linked worktree has). `None` outside a repository, on a
/// detached HEAD, or when the files cannot be read.
pub(crate) fn git_branch(folder: &Path) -> Option<String> {
    let mut dir = folder;
    let head = loop {
        let dot = dir.join(".git");
        if dot.is_dir() {
            break dot.join("HEAD");
        }
        if dot.is_file() {
            let text = std::fs::read_to_string(&dot).ok()?;
            let target = text.trim().strip_prefix("gitdir:")?.trim();
            let gitdir = PathBuf::from(target);
            let gitdir = if gitdir.is_absolute() {
                gitdir
            } else {
                dir.join(gitdir)
            };
            break gitdir.join("HEAD");
        }
        dir = dir.parent()?;
    };
    let head = std::fs::read_to_string(head).ok()?;
    let branch = head.trim().strip_prefix("ref: refs/heads/")?;
    (!branch.is_empty()).then(|| branch.to_owned())
}

/// `papote.<name>` for the names the server knows: `workspace` (its name), `folder` (absolute
/// path), `branch`, `date` (`YYYY-MM-DD`) and `time` (`HH:MM`), local time. `None` for the
/// others and for a value there is none of (no folder, no branch).
pub(crate) fn papote_value(
    name: &str,
    workspace_name: &str,
    folder: Option<&str>,
    now: &Zoned,
) -> Option<String> {
    match name {
        "workspace" => Some(workspace_name.to_owned()),
        "folder" => folder.map(str::to_owned),
        "branch" => git_branch(Path::new(folder?)),
        "date" => Some(now.strftime("%Y-%m-%d").to_string()),
        "time" => Some(now.strftime("%H:%M").to_string()),
        _ => None,
    }
}

/// The value of environment variable `name` of this process; `None` when unset or not Unicode.
pub(crate) fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

#[cfg(test)]
mod tests {
    // Test setup panics on a broken fixture: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn repo(head: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), head).unwrap();
        dir
    }

    #[test]
    fn the_branch_is_read_from_head_in_the_folder_or_a_parent() {
        let dir = repo("ref: refs/heads/feature/x\n");
        assert_eq!(git_branch(dir.path()).as_deref(), Some("feature/x"));
        let sub = dir.path().join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(git_branch(&sub).as_deref(), Some("feature/x"));
    }

    #[test]
    fn a_detached_head_or_no_repository_has_no_branch() {
        let detached = repo("0123456789abcdef0123456789abcdef01234567\n");
        assert_eq!(git_branch(detached.path()), None);
        let bare = tempfile::tempdir().unwrap();
        // A temp folder may sit inside a repository on a developer's machine; a fresh `.git`
        // file pointing nowhere stops the walk there.
        std::fs::write(bare.path().join(".git"), "gitdir: missing").unwrap();
        assert_eq!(git_branch(bare.path()), None);
        let empty = repo("ref: refs/heads/\n");
        assert_eq!(git_branch(empty.path()), None);
    }

    #[test]
    fn a_linked_worktree_reads_the_head_its_git_file_points_to() {
        let main = tempfile::tempdir().unwrap();
        let admin = main.path().join(".git/worktrees/w");
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/papote/work\n").unwrap();
        let tree = tempfile::tempdir().unwrap();
        std::fs::write(
            tree.path().join(".git"),
            format!("gitdir: {}\n", admin.display()),
        )
        .unwrap();
        assert_eq!(git_branch(tree.path()).as_deref(), Some("papote/work"));
        // A relative `gitdir` is relative to the folder holding the file.
        let rel = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(rel.path().join("real")).unwrap();
        std::fs::write(rel.path().join("real/HEAD"), "ref: refs/heads/rel\n").unwrap();
        std::fs::write(rel.path().join(".git"), "gitdir: real\n").unwrap();
        assert_eq!(git_branch(rel.path()).as_deref(), Some("rel"));
    }

    #[test]
    fn the_papote_values_the_server_knows() {
        let now: Zoned = "2026-12-30T08:05:09+01:00[Europe/Paris]".parse().unwrap();
        let dir = repo("ref: refs/heads/dev\n");
        let folder = dir.path().to_str().unwrap();
        let get = |n: &str, f: Option<&str>| papote_value(n, "Papote", f, &now);
        assert_eq!(get("workspace", None).as_deref(), Some("Papote"));
        assert_eq!(get("folder", Some(folder)).as_deref(), Some(folder));
        assert_eq!(get("folder", None), None);
        assert_eq!(get("branch", Some(folder)).as_deref(), Some("dev"));
        assert_eq!(get("branch", None), None);
        assert_eq!(get("date", None).as_deref(), Some("2026-12-30"));
        assert_eq!(get("time", None).as_deref(), Some("08:05"));
        assert_eq!(
            get("selection", None),
            None,
            "the caller's, not the server's"
        );
    }

    #[test]
    fn an_unset_variable_is_none() {
        assert_eq!(env_value("PAPOTE_TEST_SURELY_NOT_SET_7F3A"), None);
    }
}
