//! [`FileStaging`] on the disk: a folder of Papote's data folder (`staged-files`, set by the
//! binary) holding each attached file's bytes under its attachment id while it is uploaded
//! and until it is placed in its conversation's working folder. The engine deletes what is
//! removed or swept; placing moves the file out, so nothing stays here once a turn read it.
//!
//! Placing writes only below the working folder: the relative path is made of plain names
//! ([`is_plain_relative`]), its folder is checked, once made, to resolve inside the working
//! folder (a link in `.papote` cannot lead elsewhere), and a link at the file's own place is
//! refused rather than followed.

use async_trait::async_trait;
use papote_core::attachment::file::{FileStaging, StagingError, is_plain_relative};
use papote_core::ids::AttachmentId;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The staging folder on the disk.
pub struct DiskFileStaging {
    dir: PathBuf,
    /// One write at a time: an append checks the length, then writes.
    writing: tokio::sync::Mutex<()>,
}

impl DiskFileStaging {
    /// Staged files in `dir`, made when the first file is staged.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            writing: tokio::sync::Mutex::new(()),
        }
    }

    /// Where the bytes of `id` are staged. An id is a prefixed ULID: one plain file name.
    fn path_of(&self, id: &AttachmentId) -> PathBuf {
        self.dir.join(id.as_str())
    }
}

/// Runs `f` on the blocking pool; the disk never blocks the runtime.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, StagingError> + Send + 'static,
) -> Result<T, StagingError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| StagingError::Io(e.to_string()))?
}

fn io(e: std::io::Error) -> StagingError {
    StagingError::Io(e.to_string())
}

fn create_sync(dir: &Path, path: &Path) -> Result<(), StagingError> {
    fs::create_dir_all(dir).map_err(io)?;
    fs::File::create(path).map_err(io)?;
    Ok(())
}

fn append_sync(path: &Path, offset: u64, bytes: &[u8]) -> Result<u64, StagingError> {
    let mut file = fs::OpenOptions::new().append(true).open(path).map_err(io)?;
    let received = file.metadata().map_err(io)?.len();
    if received != offset {
        return Err(StagingError::WrongOffset { offset, received });
    }
    file.write_all(bytes).map_err(io)?;
    file.flush().map_err(io)?;
    Ok(received + bytes.len() as u64)
}

fn len_sync(path: &Path) -> Result<Option<u64>, StagingError> {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => Ok(Some(meta.len())),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(e)),
    }
}

/// Up to `max` bytes of `path` from `offset`; `None` when it is no file.
fn read_sync(path: &Path, offset: u64, max: usize) -> Result<Option<Vec<u8>>, StagingError> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
    };
    if !file.metadata().map_err(io)?.is_file() {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(offset)).map_err(io)?;
    let mut bytes = Vec::new();
    file.take(max as u64).read_to_end(&mut bytes).map_err(io)?;
    Ok(Some(bytes))
}

fn remove_sync(path: &Path) -> Result<(), StagingError> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
        _ => Ok(()),
    }
}

fn staged_sync(dir: &Path) -> Result<Vec<AttachmentId>, StagingError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(e)),
    };
    Ok(entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter_map(|name| AttachmentId::parse(&name).ok())
        .collect())
}

#[async_trait]
impl FileStaging for DiskFileStaging {
    async fn create(&self, id: &AttachmentId) -> Result<(), StagingError> {
        let _w = self.writing.lock().await;
        let (dir, path) = (self.dir.clone(), self.path_of(id));
        blocking(move || create_sync(&dir, &path)).await
    }

    async fn append(
        &self,
        id: &AttachmentId,
        offset: u64,
        bytes: Vec<u8>,
    ) -> Result<u64, StagingError> {
        let _w = self.writing.lock().await;
        let path = self.path_of(id);
        blocking(move || append_sync(&path, offset, &bytes)).await
    }

    async fn len(&self, id: &AttachmentId) -> Result<Option<u64>, StagingError> {
        let path = self.path_of(id);
        blocking(move || len_sync(&path)).await
    }

    async fn remove(&self, id: &AttachmentId) -> Result<(), StagingError> {
        let _w = self.writing.lock().await;
        let path = self.path_of(id);
        blocking(move || remove_sync(&path)).await
    }

    async fn place(
        &self,
        id: &AttachmentId,
        folder: &Path,
        relative: &str,
    ) -> Result<bool, StagingError> {
        let _w = self.writing.lock().await;
        let (staged, folder, relative) =
            (self.path_of(id), folder.to_path_buf(), relative.to_owned());
        blocking(move || place(&staged, &folder, &relative)).await
    }

    async fn read(
        &self,
        id: &AttachmentId,
        offset: u64,
        max: usize,
    ) -> Result<Option<Vec<u8>>, StagingError> {
        let path = self.path_of(id);
        blocking(move || read_sync(&path, offset, max)).await
    }

    async fn staged(&self) -> Result<Vec<AttachmentId>, StagingError> {
        let dir = self.dir.clone();
        blocking(move || staged_sync(&dir)).await
    }
}

/// Moves `staged` to `relative` inside `folder` (see the module's checks). `Ok(false)` when
/// nothing is staged.
fn place(staged: &Path, folder: &Path, relative: &str) -> Result<bool, StagingError> {
    if !is_plain_relative(relative) {
        return Err(StagingError::Outside(relative.to_owned()));
    }
    match fs::metadata(staged) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(io(e)),
    }
    let outside = || StagingError::Outside(relative.to_owned());
    let (parents, file_name) = relative.rsplit_once('/').unwrap_or(("", relative));
    let root = fs::canonicalize(folder).map_err(io)?;
    // Walked one folder at a time from the working folder: a link met on the way must lead
    // back inside it before anything is made below it, so nothing is created outside.
    let mut real_parent = root.clone();
    for part in parents.split('/').filter(|p| !p.is_empty()) {
        let next = real_parent.join(part);
        match fs::symlink_metadata(&next) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let target = fs::canonicalize(&next).map_err(io)?;
                if !target.starts_with(&root) {
                    return Err(outside());
                }
                real_parent = target;
            }
            Ok(_) => real_parent = next,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&next).map_err(io)?;
                real_parent = next;
            }
            Err(e) => return Err(io(e)),
        }
    }
    let real_parent = fs::canonicalize(&real_parent).map_err(io)?;
    if !real_parent.starts_with(&root) {
        return Err(outside());
    }
    let dest = real_parent.join(file_name);
    if let Ok(meta) = fs::symlink_metadata(&dest)
        && (meta.file_type().is_symlink() || meta.is_dir())
    {
        return Err(StagingError::Outside(format!(
            "{relative} is a link or a folder"
        )));
    }
    // Another volume cannot take a rename: copied, then the staged copy deleted.
    if fs::rename(staged, &dest).is_err() {
        copy_new(staged, &dest)?;
        fs::remove_file(staged).map_err(io)?;
    }
    Ok(true)
}

/// Copies `from` to `to`, which is created with `create_new`: a link or a file put there after
/// the check above makes the copy fail rather than be written through. A plain file already
/// there (the rename would have replaced it) is removed first.
fn copy_new(from: &Path, to: &Path) -> Result<(), StagingError> {
    match fs::symlink_metadata(to) {
        Ok(meta) if meta.is_file() => fs::remove_file(to).map_err(io)?,
        Ok(_) => {
            return Err(StagingError::Outside(
                "the destination is a link".to_owned(),
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io(e)),
    }
    let mut source = fs::File::open(from).map_err(io)?;
    let mut dest = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(io)?;
    let copied = std::io::copy(&mut source, &mut dest).map_err(io);
    if copied.is_err() {
        let _ = fs::remove_file(to);
    }
    copied.map(|_| ())
}

#[cfg(test)]
#[path = "file_staging_tests.rs"]
mod tests;
