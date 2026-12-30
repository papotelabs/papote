//! Reading and writing the store's file. A write goes to a temporary file in the same folder,
//! flushed to disk, then renamed over the file, so a crash leaves the old file or the new one,
//! never half of either.

use crate::envelope::Envelope;
use std::io::Write as _;
use std::path::Path;

/// What is on disk.
#[derive(Debug)]
pub enum OnDisk {
    /// No file yet.
    Missing,
    /// A file in this build's format.
    Read(Envelope),
    /// A file that cannot be read as one (damaged, another format).
    Unreadable(String),
}

/// Reads the file at `path`.
pub fn read(path: &Path) -> OnDisk {
    let text = match std::fs::read(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return OnDisk::Missing,
        Err(e) => return OnDisk::Unreadable(e.to_string()),
    };
    match serde_json::from_slice::<Envelope>(&text) {
        Ok(env) if env.format == crate::envelope::FORMAT => OnDisk::Read(env),
        Ok(env) => OnDisk::Unreadable(format!("format {} is not known", env.format)),
        Err(e) => OnDisk::Unreadable(format!("not a secret store file ({e})")),
    }
}

/// Flushes a folder, so a rename in it survives a power cut. Held by each store
/// ([`crate::Inner::sync`]): the OS's ([`os_folder_sync`]), or a test's that fails for that store
/// alone.
pub(crate) type FolderSync = std::sync::Arc<SyncFn>;

/// What flushes a folder: [`FolderSync`] borrowed.
pub(crate) type SyncFn = dyn Fn(&Path) -> std::io::Result<()> + Send + Sync;

/// The OS's folder flush.
pub(crate) fn os_folder_sync() -> FolderSync {
    std::sync::Arc::new(sync_folder)
}

/// How a write that put its file in place ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Written {
    /// The file is in place and its folder flushed: it survives a power cut.
    Sure,
    /// The file is in place (the rename committed: the next read finds it), but its folder
    /// could not be flushed, so a power cut may still bring the old file back. Why, in the
    /// OS's words (never a value).
    Unsure(String),
}

/// Writes `env` to `path` atomically, flushing the folder with `sync`. `Err` only when the old
/// file is still in place (nothing was written); once the rename is done, a failed flush is
/// [`Written::Unsure`], never an error: the new file is the store's from then on.
pub(crate) fn write(path: &Path, env: &Envelope, sync: &SyncFn) -> std::io::Result<Written> {
    let text = serde_json::to_vec_pretty(env).map_err(std::io::Error::other)?;
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other("the store's file has no folder"))?;
    std::fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("the store's file has no name"))?
        .to_string_lossy();
    let mut suffix = [0u8; 6];
    getrandom::fill(&mut suffix).map_err(|e| std::io::Error::other(e.to_string()))?;
    let suffix: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let tmp = dir.join(format!(".{name}.{suffix}.tmp"));
    let installed = (|| {
        let mut file = create_private(&tmp)?;
        file.write_all(&text)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = installed {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(match sync(dir) {
        Ok(()) => Written::Sure,
        Err(e) => Written::Unsure(e.to_string()),
    })
}

/// Flushes the folder, so the rename itself survives a crash.
#[cfg(unix)]
fn sync_folder(dir: &Path) -> std::io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

/// Windows cannot open a folder to flush it: the rename is as durable as the OS makes it.
#[cfg(not(unix))]
fn sync_folder(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

/// A new file only its owner may read, where the OS lets the program say so.
fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}
