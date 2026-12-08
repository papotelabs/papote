//! Checking a workspace folder before the engine records it (`settings.set` with
//! `settings.folder`): the core does no IO, so the server checks that the path is absolute
//! and names an existing folder. `null` (clearing it) needs no check.

use crate::rpc::{RpcError, codes};
use papote_core::plugin::granted_roots::is_network_path;
use std::path::PathBuf;

/// Why `text` cannot be a workspace folder, as the `-32602` message the shell shows; `None`
/// when it can. Off the async threads (it reads the file system).
pub async fn problem(text: &str) -> Option<String> {
    let path = PathBuf::from(text);
    if text.trim().is_empty() {
        return Some("folder must be a path, or null to clear it".into());
    }
    // Before any file system call: touching `\\host\share` makes Windows send NTLM
    // credentials to that host.
    if is_network_path(text) {
        return Some(format!(
            r"folder {text:?} is a \\?\ or network (UNC) path, which is not accepted"
        ));
    }
    if !path.is_absolute() {
        return Some(format!("folder {text:?} is not an absolute path"));
    }
    let shown = text.to_owned();
    let checked = tokio::task::spawn_blocking(move || std::fs::metadata(&path)).await;
    match checked {
        Err(e) => Some(format!("folder {shown:?} could not be checked: {e}")),
        Ok(Err(e)) => Some(format!("folder {shown:?} cannot be read: {e}")),
        Ok(Ok(m)) if !m.is_dir() => Some(format!("folder {shown:?} is not a folder")),
        Ok(Ok(_)) => None,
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

    use super::problem;

    #[tokio::test]
    async fn only_an_existing_absolute_folder_passes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_str().unwrap().to_owned();
        assert_eq!(problem(&dir).await, None);

        let file = tmp.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let file = file.to_str().unwrap().to_owned();
        assert!(problem(&file).await.unwrap().contains("not a folder"));

        let gone = tmp.path().join("gone");
        let gone = gone.to_str().unwrap().to_owned();
        assert!(problem(&gone).await.unwrap().contains("cannot be read"));

        let relative = problem("some/where").await.unwrap();
        assert!(relative.contains("not an absolute path"), "{relative}");
        assert!(problem("  ").await.unwrap().contains("null"));
    }

    #[tokio::test]
    async fn a_network_path_is_refused_before_the_disk_is_touched() {
        for text in [
            r"\\host\share",
            "//host/share",
            r"\\?\UNC\host\share",
            r"\\?\C:\x",
        ] {
            let why = problem(text).await.unwrap();
            assert!(why.contains("network (UNC)"), "{text}: {why}");
        }
    }
}
