//! The disk check of an absolute folder setting ([`FolderProbe`]): the core judged the text
//! (absolute, no `..`, not a network path); here the folder must exist, be a folder and be
//! readable. It is answered resolved, links and junctions followed, so the grant and the value
//! name the folder itself and a link cannot dress up a root or Papote's data, which the core
//! then refuses ([`papote_core::plugin::settings::folder::judge`]).

use crate::fs_read::normalise;
use async_trait::async_trait;
use papote_core::plugin::granted_roots::is_network_path;
use papote_core::plugin::settings::folder::FolderProbe;
use std::path::{Path, PathBuf};

/// The server's disk.
pub(crate) struct DiskFolders;

#[async_trait]
impl FolderProbe for DiskFolders {
    async fn folder(&self, path: &str) -> Result<String, String> {
        // Before any file system call: touching `\\host\share` makes Windows send NTLM
        // credentials to that host.
        if is_network_path(path) {
            return Err(format!(
                r"{path:?} is a \\?\ or network (UNC) path, which is not accepted"
            ));
        }
        let at = PathBuf::from(path);
        tokio::task::spawn_blocking(move || resolve(&at))
            .await
            .map_err(|e| format!("{path:?} could not be checked: {e}"))?
    }
}

/// `path` resolved to the folder it names, as shown (no `\\?\` prefix on a local drive).
fn resolve(path: &Path) -> Result<String, String> {
    let shown = path.display();
    let real = std::fs::canonicalize(path).map_err(|e| format!("{shown} cannot be read: {e}"))?;
    let meta = std::fs::metadata(&real).map_err(|e| format!("{shown} cannot be read: {e}"))?;
    if !meta.is_dir() {
        return Err(format!("{shown} is not a folder"));
    }
    let resolved = normalise(&real);
    let text = resolved
        .to_str()
        .ok_or_else(|| format!("{shown} is not a name Papote can keep (not valid Unicode)"))?;
    // A mapped drive or a link may lead to a share: refused as the text would be.
    if is_network_path(text) {
        return Err(format!(
            "{shown} leads to a network share, which is not accepted"
        ));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[tokio::test]
    async fn only_an_existing_folder_passes_resolved() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("repos");
        std::fs::create_dir(&dir).unwrap();
        let got = DiskFolders.folder(dir.to_str().unwrap()).await.unwrap();
        assert_eq!(
            PathBuf::from(&got).canonicalize().unwrap(),
            dir.canonicalize().unwrap()
        );
        assert!(!got.starts_with(r"\\?\"), "{got}");

        let file = tmp.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let why = DiskFolders
            .folder(file.to_str().unwrap())
            .await
            .unwrap_err();
        assert!(why.contains("not a folder"), "{why}");

        let gone = tmp.path().join("gone");
        let why = DiskFolders
            .folder(gone.to_str().unwrap())
            .await
            .unwrap_err();
        assert!(why.contains("cannot be read"), "{why}");
    }

    #[tokio::test]
    async fn a_network_path_is_refused_before_the_disk_is_touched() {
        for text in [r"\\host\share", "//host/share", r"\\?\C:\x"] {
            let why = DiskFolders.folder(text).await.unwrap_err();
            assert!(why.contains("network (UNC)"), "{text}: {why}");
        }
    }
}
