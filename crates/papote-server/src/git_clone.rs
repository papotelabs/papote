//! Cloning a repository for `papote.create_workspace` (`folder.kind: "clone"`), through
//! `papote-process`: git found on `PATH` only when a clone is asked, a run bounded in time and
//! output, and no prompt (`GIT_TERMINAL_PROMPT=0`): a repository that needs a login works only
//! through the person's git credential helper. Papote handles no token.
//!
//! The URL has been checked by the core ([`papote_core::create_workspace::check_url`]): a remote
//! transport, never an option. git is also told to refuse the `ext` and `file` transports, and
//! the URL follows `--`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a clone may run before its process tree is killed.
pub const CLONE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Bytes kept of git's output, for the error text.
const MAX_OUTPUT: usize = 64 * 1024;

/// Most characters of git's words in an error result.
const MAX_ERROR_CHARS: usize = 600;

/// `git` on `path_var` (a `PATH` value): `git.exe` on Windows, `git` elsewhere, in the first
/// absolute folder that has it. Blocking.
pub fn locate_git(path_var: Option<&OsString>) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "git.exe" } else { "git" };
    std::env::split_paths(path_var?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(exe))
        .find(|p| p.is_file())
}

/// Why a clone failed: git's last words, or the timeout.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CloneError {
    /// git could not be started.
    #[error("git could not be started: {0}")]
    Start(String),
    /// git ran past [`CLONE_TIMEOUT`] and was stopped.
    #[error("the clone took longer than {} minutes and was stopped", .0.as_secs() / 60)]
    TimedOut(Duration),
    /// git said no.
    #[error("git could not clone the repository: {0}")]
    Refused(String),
}

/// Clones `url` into `into` with `git`, within `timeout`. What git left behind on a failure is
/// the caller's to remove.
pub async fn clone(
    git: &Path,
    url: &str,
    into: &Path,
    timeout: Duration,
) -> Result<(), CloneError> {
    let spec = papote_process::Spec::new(git)
        .args([
            "-c",
            "protocol.ext.allow=never",
            "-c",
            "protocol.file.allow=never",
        ])
        .args(["clone", "--quiet", "--"])
        .arg(url)
        .arg(into)
        .env("GIT_TERMINAL_PROMPT", "0");
    let limits = papote_process::Limits {
        timeout,
        max_output: MAX_OUTPUT,
    };
    let finished = papote_process::run(&spec, limits)
        .await
        .map_err(|e| CloneError::Start(e.to_string()))?;
    match finished.status {
        None => Err(CloneError::TimedOut(timeout)),
        Some(status) if status.success() => Ok(()),
        Some(status) => Err(CloneError::Refused(words(&finished.stderr, status))),
    }
}

/// git's error output, trimmed and cut, or its exit status when it said nothing.
fn words(stderr: &[u8], status: std::process::ExitStatus) -> String {
    let text = String::from_utf8_lossy(stderr);
    let text = text.trim();
    if text.is_empty() {
        return format!("git ended with {status}");
    }
    let count = text.chars().count();
    if count <= MAX_ERROR_CHARS {
        return text.to_owned();
    }
    // The end says why; the start is usually "Cloning into …".
    let tail: String = text.chars().skip(count - MAX_ERROR_CHARS).collect();
    format!("…{tail}")
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn git_is_found_only_in_an_absolute_folder_of_the_path() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = if cfg!(windows) { "git.exe" } else { "git" };
        assert_eq!(locate_git(None), None);
        assert_eq!(locate_git(Some(&OsString::new())), None);
        let path = std::env::join_paths([tmp.path()]).unwrap();
        assert_eq!(locate_git(Some(&path)), None);
        std::fs::write(tmp.path().join(exe), "").unwrap();
        assert_eq!(locate_git(Some(&path)), Some(tmp.path().join(exe)));
        let relative = std::env::join_paths(["bin"]).unwrap();
        assert_eq!(locate_git(Some(&relative)), None);
    }

    /// Only where git is installed: an unreachable repository fails fast with git's words.
    #[tokio::test]
    async fn a_failed_clone_says_why() {
        let Some(git) = locate_git(std::env::var_os("PATH").as_ref()) else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let into = tmp.path().join("r");
        // Loopback port 9 (discard): refused at once, nothing leaves this computer.
        let err = clone(&git, "https://127.0.0.1:9/r.git", &into, CLONE_TIMEOUT)
            .await
            .unwrap_err();
        assert!(matches!(err, CloneError::Refused(_)), "{err:?}");
        assert!(err.to_string().contains("127.0.0.1"), "{err}");
    }
}
