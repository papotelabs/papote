//! Checking a workspace folder before the engine records it (`settings.set` with
//! `settings.folder`, `workspace.create`, and the create-workspace tool opening a folder): the
//! core does no IO, so the server checks that the path is absolute and names an existing
//! folder. `null` (clearing it) needs no check.
//!
//! The reasons are sentences a person reads under the folder field: no quoted path (they
//! typed it) and no OS error code.

use crate::rpc::{RpcError, codes};
use papote_core::plugin::granted_roots::is_network_path;
use std::io::ErrorKind;
use std::path::PathBuf;

/// A path that is blank or not absolute.
const NOT_ABSOLUTE: &str = "Give the folder's full path.";
/// A network (`\\host\share`) or `\\?\` path.
const NETWORK: &str = "Network paths are not accepted: choose a folder on this computer.";
/// A path where nothing is (the shell's folder picker says the same).
const MISSING: &str = "There is no folder at this path.";
/// A path that names a file.
const A_FILE: &str = "This path is a file, not a folder.";
/// A folder the system refuses to let Papote read.
const DENIED: &str = "Papote is not allowed to read this folder.";

/// Why `text` cannot be a workspace folder, as the `-32602` message the shell shows; `None`
/// when it can. Off the async threads (it reads the file system).
pub async fn problem(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return Some(NOT_ABSOLUTE.into());
    }
    // Before any file system call: touching `\\host\share` makes Windows send NTLM
    // credentials to that host.
    if is_network_path(text) {
        return Some(NETWORK.into());
    }
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Some(NOT_ABSOLUTE.into());
    }
    let checked = tokio::task::spawn_blocking(move || std::fs::metadata(&path)).await;
    match checked {
        Err(_) => Some("The folder could not be checked. Try again.".into()),
        Ok(Err(e)) => Some(unreadable(&e)),
        Ok(Ok(m)) if !m.is_dir() => Some(A_FILE.into()),
        Ok(Ok(_)) => None,
    }
}

/// Why a folder whose metadata failed with `e` cannot be used, by its kind; for a kind without
/// a sentence of its own, the system's words without their `(os error N)`.
fn unreadable(e: &std::io::Error) -> String {
    match e.kind() {
        // A file in the middle of the path: no folder there either.
        ErrorKind::NotFound | ErrorKind::NotADirectory => MISSING.into(),
        ErrorKind::PermissionDenied => DENIED.into(),
        _ => {
            let words = e.to_string();
            let words = without_os_code(&words).trim_end_matches('.');
            format!("This folder cannot be read: {words}.")
        }
    }
}

/// `words` without the ` (os error N)` Rust adds to an OS error's text.
fn without_os_code(words: &str) -> &str {
    match words.rfind(" (os error ") {
        Some(at) if words.ends_with(')') => words[..at].trim_end(),
        _ => words.trim_end(),
    }
}

/// [`problem`] as the method's error.
pub(crate) async fn check(text: &str) -> Result<(), RpcError> {
    match problem(text).await {
        Some(why) => Err(RpcError::new(codes::INVALID_PARAMS, why)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::io::Error;

    #[tokio::test]
    async fn only_an_existing_absolute_folder_passes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_str().unwrap().to_owned();
        assert_eq!(problem(&dir).await, None);

        let file = tmp.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let file = file.to_str().unwrap().to_owned();
        assert_eq!(problem(&file).await.as_deref(), Some(A_FILE));
        let under_file = format!("{file}{}x", std::path::MAIN_SEPARATOR);
        assert_eq!(problem(&under_file).await.as_deref(), Some(MISSING));

        let gone = tmp.path().join("gone");
        let gone = gone.to_str().unwrap().to_owned();
        assert_eq!(problem(&gone).await.as_deref(), Some(MISSING));

        assert_eq!(problem("some/where").await.as_deref(), Some(NOT_ABSOLUTE));
        assert_eq!(problem("  ").await.as_deref(), Some(NOT_ABSOLUTE));
    }

    #[tokio::test]
    async fn a_network_path_is_refused_before_the_disk_is_touched() {
        for text in [
            r"\\host\share",
            "//host/share",
            r"\\?\UNC\host\share",
            r"\\?\C:\x",
        ] {
            assert_eq!(problem(text).await.as_deref(), Some(NETWORK), "{text}");
        }
    }

    #[test]
    fn a_read_failure_is_said_in_a_sentence_without_its_os_code() {
        let said = |kind, words: &str| unreadable(&Error::new(kind, words.to_owned()));
        assert_eq!(said(ErrorKind::NotFound, "x"), MISSING);
        assert_eq!(said(ErrorKind::PermissionDenied, "x"), DENIED);
        assert_eq!(
            said(ErrorKind::Other, "The device is not ready. (os error 21)"),
            "This folder cannot be read: The device is not ready."
        );
        assert_eq!(
            said(ErrorKind::Other, "stale handle"),
            "This folder cannot be read: stale handle."
        );
    }

    #[test]
    fn every_reason_is_a_plain_sentence() {
        for why in [NOT_ABSOLUTE, NETWORK, MISSING, A_FILE, DENIED] {
            assert!(why.ends_with('.'), "{why}");
            assert!(!why.contains('"') && !why.contains("os error"), "{why}");
        }
    }
}
