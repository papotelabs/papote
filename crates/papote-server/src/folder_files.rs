//! [`FolderFiles`] on the disk, for `papote.show_file`: a file of the working folder is read
//! only when it is a regular file that, once every link is resolved, lies inside the folder.
//! The core has already refused an absolute path and `..`; the links are checked here.

use async_trait::async_trait;
use papote_core::show_file::{FolderFiles, FolderReadError};
use std::fs;
use std::io::Read;
use std::path::Path;

/// Reads the working folder's files on the disk.
#[derive(Debug, Default, Clone, Copy)]
pub struct DiskFolderFiles;

fn io(e: &std::io::Error) -> FolderReadError {
    match e.kind() {
        std::io::ErrorKind::NotFound => FolderReadError::Missing,
        _ => FolderReadError::Io(e.to_string()),
    }
}

fn read_sync(folder: &Path, relative: &str, max: u64) -> Result<Vec<u8>, FolderReadError> {
    let root = fs::canonicalize(folder).map_err(|e| io(&e))?;
    let real = fs::canonicalize(root.join(relative)).map_err(|e| io(&e))?;
    if !real.starts_with(&root) {
        return Err(FolderReadError::Outside);
    }
    // A folder cannot be opened as a file on every system: told apart first.
    if !fs::metadata(&real).map_err(|e| io(&e))?.is_file() {
        return Err(FolderReadError::NotAFile);
    }
    // Opened by its resolved path, then read at most `max + 1` bytes: a file that grew since
    // the check is still bounded.
    let file = fs::File::open(&real).map_err(|e| io(&e))?;
    let meta = file.metadata().map_err(|e| io(&e))?;
    if meta.len() > max {
        return Err(FolderReadError::TooBig {
            size: meta.len(),
            max,
        });
    }
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| io(&e))?;
    if bytes.len() as u64 > max {
        return Err(FolderReadError::TooBig {
            size: bytes.len() as u64,
            max,
        });
    }
    Ok(bytes)
}

#[async_trait]
impl FolderFiles for DiskFolderFiles {
    async fn read(
        &self,
        folder: &Path,
        relative: &str,
        max_bytes: u64,
    ) -> Result<Vec<u8>, FolderReadError> {
        let (folder, relative) = (folder.to_path_buf(), relative.to_owned());
        tokio::task::spawn_blocking(move || read_sync(&folder, &relative, max_bytes))
            .await
            .map_err(|e| FolderReadError::Io(e.to_string()))?
    }
}

#[cfg(test)]
#[path = "folder_files_tests.rs"]
mod tests;
