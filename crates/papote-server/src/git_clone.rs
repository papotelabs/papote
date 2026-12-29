//! Cloning a repository for `papote.create_workspace` (`folder.kind: "clone"`), through
//! `papote-process`: git found on `PATH` only when a clone is asked, a run bounded in time and
//! output, and no prompt (`GIT_TERMINAL_PROMPT=0`): a repository that needs a login works only
//! through the person's git credential helper. Papote handles no token.
//!
//! The URL has been checked by the core ([`papote_core::create_workspace::check_url`]): a remote
//! transport, never an option. git is also told to refuse the `ext` and `file` transports, and
//! the URL follows `--`.
//!
//! **Its environment is an allow-list** ([`PASSED_ENV`]), as a plugin's programs' is built
//! (wiki: Threat model, Who starts what): what git and the helpers it starts need to find the
//! person's config, credentials and ssh agent, and nothing else, so the provider keys and the
//! other secrets of the sidecar's environment never reach them, nor `GIT_*` settings that
//! would change what git runs (`GIT_SSH_COMMAND`, `GIT_CONFIG_*`). ssh runs with
//! `BatchMode=yes`, so it fails rather than prompt.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a clone may run before its process tree is killed.
pub const CLONE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Bytes kept of git's output, for the error text.
const MAX_OUTPUT: usize = 64 * 1024;

/// Most characters of git's words in an error result.
const MAX_ERROR_CHARS: usize = 600;

/// The variables of the sidecar's environment a clone keeps (names without regard to case):
/// where programs and the person's files are, the system's own, the ssh agent, the locale
/// and the person's proxy. Anything else is not passed.
pub const PASSED_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "CommonProgramFiles",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "USER",
    "USERNAME",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "XDG_CONFIG_HOME",
    "XDG_RUNTIME_DIR",
    "SSH_AUTH_SOCK",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
];

/// What of `vars` (the sidecar's environment) a clone is given: those [`PASSED_ENV`] names.
fn passed(vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
    vars.filter(|(name, _)| {
        let name = name.to_string_lossy();
        PASSED_ENV
            .iter()
            .any(|kept| kept.eq_ignore_ascii_case(&name))
    })
    .collect()
}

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
    let mut spec = papote_process::Spec::new(git).env_clear();
    for (name, value) in passed(std::env::vars_os()) {
        spec = spec.env(name, value);
    }
    let spec = spec
        .args([
            "-c",
            "protocol.ext.allow=never",
            "-c",
            "protocol.file.allow=never",
        ])
        .args(["clone", "--quiet", "--"])
        .arg(url)
        .arg(into)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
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
    let text = redact_credentials(&String::from_utf8_lossy(stderr));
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

/// `text` with the user information of every URL in it (`user:pass@` of
/// `https://user:pass@host/…`) replaced by `***@`: git echoes the URL it was given in its errors.
fn redact_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        // The authority ends at the first `/`, `?`, `#`, quote or white space.
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '\'' | '"'))
            .unwrap_or(tail.len());
        let (authority, after) = tail.split_at(end);
        match authority.rfind('@') {
            Some(i) => {
                out.push_str("***");
                out.push_str(&authority[i..]);
            }
            None => out.push_str(authority),
        }
        rest = after;
    }
    out.push_str(rest);
    out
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

    #[test]
    fn credentials_in_urls_are_redacted_from_git_errors() {
        let secret = ["pa", "ss"].concat();
        let err = format!(
            "fatal: unable to access 'https://bob:{secret}@example.com/r.git/': timed out\n\
             remote: see https://tok@host and http://plain.example/x, ssh://git@h:22/r"
        );
        let clean = redact_credentials(&err);
        assert!(!clean.contains(&secret) && !clean.contains("bob") && !clean.contains("tok"));
        assert!(clean.contains("'https://***@example.com/r.git/'"));
        assert!(clean.contains("https://***@host and http://plain.example/x"));
        assert!(clean.contains("ssh://***@h:22/r"));
        assert_eq!(redact_credentials("no url here"), "no url here");
        assert_eq!(redact_credentials("a://"), "a://");
    }

    #[test]
    fn a_clone_gets_only_the_variables_it_needs() {
        let env = [
            ("Path", "C:/bin"),
            ("ANTHROPIC_API_KEY", "sk-x"),
            ("OPENAI_API_KEY", "sk-y"),
            ("GIT_SSH_COMMAND", "evil"),
            ("GIT_CONFIG_COUNT", "1"),
            ("HOME", "/home/me"),
            ("SSH_AUTH_SOCK", "/run/agent"),
            ("PAPOTE_TOKEN", "t"),
        ];
        let kept = passed(
            env.iter()
                .map(|(k, v)| (OsString::from(k), OsString::from(v))),
        );
        let names: Vec<_> = kept
            .iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Path", "HOME", "SSH_AUTH_SOCK"]);
    }

    /// Only where git is installed: an unreachable repository fails fast with git's words.
    #[tokio::test]
    async fn a_failed_clone_says_why() {
        let Some(git) = locate_git(std::env::var_os("PATH").as_ref()) else {
            eprintln!("a_failed_clone_says_why: skipped, git is not on PATH");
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
