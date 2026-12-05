//! What a reader of the repository (`verify-image`) keeps between runs, so a copy served later
//! can never take it back in time.
//!
//! TUF refuses a timestamp or snapshot older than the last one the reader trusted, but only if
//! the reader remembers it. Without a state folder `tough` uses a throwaway one, and a host (or
//! a mirror) could serve an older copy, still within its expiry, holding an image since yanked
//! or a channel since moved. The state folder keeps the last trusted metadata, one subfolder
//! per trusted root (so two repositories never mix), and must live outside the copy being
//! read, as the trusted root must: the copy's own `1.root.json` comes with the copy and
//! anchors nothing.

use crate::Error;
use crate::paths::is_inside;
use crate::repo::Repo;
use std::path::{Path, PathBuf};

/// The folder name under the per-user state folder.
const APP_FOLDER: &str = "papote-publish";

/// The subfolder that holds the TUF state.
const STATE_FOLDER: &str = "tuf-state";

/// The default state folder: per user, outside any repository.
/// - Windows: `%LOCALAPPDATA%\papote-publish\tuf-state`;
/// - macOS: `~/Library/Application Support/papote-publish/tuf-state`;
/// - elsewhere: `$XDG_STATE_HOME/papote-publish/tuf-state`, else
///   `~/.local/state/papote-publish/tuf-state`.
///
/// `None` when the environment names no home: `--state` must then be given.
pub fn default_state_dir() -> Option<PathBuf> {
    let env = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library").join("Application Support")
    } else {
        env("XDG_STATE_HOME").or_else(|| Some(env("HOME")?.join(".local").join("state")))?
    };
    Some(base.join(APP_FOLDER).join(STATE_FOLDER))
}

/// The state subfolder of `root` under `state`: named by the start of the root's SHA-256.
pub fn state_for(state: &Path, root: &[u8]) -> PathBuf {
    let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, root);
    let name: String = sum.as_ref()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    state.join(name)
}

/// Refuses a trusted root or a state folder inside the repository folder being read: both
/// would then come from whoever wrote the copy. Judged on the real paths ([`is_inside`]).
pub async fn check_outside(repo: &Repo, root: &Path, state: &Path) -> Result<(), Error> {
    if is_inside(root, repo.dir()).await? {
        return Err(Error::Invalid(format!(
            "The trusted root {} is inside the repository folder {}: a copy's own root trusts \
             whoever made the copy. Give a root.json you keep apart (from Papote's release, or \
             saved when you first trusted the repository).",
            root.display(),
            repo.dir().display()
        )));
    }
    if is_inside(state, repo.dir()).await? {
        return Err(Error::Invalid(format!(
            "The state folder {} is inside the repository folder {}: keep it apart, or leave \
             --state out for the per-user default.",
            state.display(),
            repo.dir().display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_root_has_its_own_state() {
        let state = Path::new("state");
        let a = state_for(state, b"root a");
        assert_eq!(a, state_for(state, b"root a"));
        assert_ne!(a, state_for(state, b"root b"));
        assert_eq!(a.parent(), Some(state));
        assert_eq!(a.file_name().unwrap().len(), 16);
    }

    #[test]
    fn the_default_state_is_per_user() {
        // Every CI and desktop environment names a home.
        let dir = default_state_dir().unwrap();
        assert!(
            dir.ends_with(Path::new(APP_FOLDER).join(STATE_FOLDER)),
            "{dir:?}"
        );
    }

    #[tokio::test]
    async fn a_root_or_state_inside_the_repository_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = Repo::at(&tmp.path().join("repo")).unwrap();
        std::fs::create_dir_all(repo.metadata_dir()).unwrap();
        let apart = tmp.path().join("trusted-root.json");
        let state = tmp.path().join("state");
        assert!(check_outside(&repo, &apart, &state).await.is_ok());

        let own = repo.root_path();
        let err = check_outside(&repo, &own, &state).await.unwrap_err();
        assert!(err.to_string().contains("trusted root"), "{err}");
        let sneaky = tmp
            .path()
            .join("x")
            .join("..")
            .join("repo")
            .join("root.json");
        assert!(check_outside(&repo, &sneaky, &state).await.is_err());

        let inside = repo.dir().join("state");
        let err = check_outside(&repo, &apart, &inside).await.unwrap_err();
        assert!(err.to_string().contains("state folder"), "{err}");
    }
}
