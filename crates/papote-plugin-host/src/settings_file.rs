//! The disk side of plugin settings: `<workspace folder>/.papote/settings/<plugin id>.json`, a
//! file a cloned repository controls (wiki: Threat model, hostile party 5). So it is read only
//! as a regular file of at most [`MAX_FILE`], never through a link, and written only through a
//! fresh file; every function here blocks.
//!
//! - **No link on the way.** `.papote` and `.papote/settings` must be real folders: a link (on
//!   Windows any reparse point, a junction included) would lead reads and writes elsewhere
//!   (`~/.config`, `~/.ssh`). Checked when looking, reading, writing and deleting, and again
//!   once a write has made the folders.
//! - **Reading.** The file is opened without following a link (`O_NOFOLLOW`, or
//!   `FILE_FLAG_OPEN_REPARSE_POINT` on Windows) and, on Unix, without waiting for a FIFO's writer
//!   (`O_NONBLOCK`); what was opened must be a regular file, and at most `MAX_FILE + 1` bytes are
//!   read through that one handle, so a device (`/dev/zero`), a FIFO or a file that grows after
//!   it was looked at is stopped.
//! - **Writing.** The text goes to `.<id>.json.<random>.tmp`, created with `create_new` (which
//!   refuses any existing name, a symbolic, dangling or hard link included), then is renamed over
//!   the file: a name planted beside it is never opened (the approach of the server's
//!   `atomic_file`). A rename over a link replaces the link, not its target.

use papote_core::plugin::settings::{MAX_FILE, SETTINGS_DIR};
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What was seen of a settings file, to tell a change without reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Seen {
    /// The workspace has no folder.
    NoFolder,
    /// The workspace's folder is not there.
    FolderGone,
    /// `.papote` or `.papote/settings` is a link or not a folder: why, nothing is read.
    Unsafe(String),
    /// No settings file.
    Absent,
    /// A file (or a link, or a device: [`read`] tells) of this size and modification time.
    File(u64, Option<SystemTime>),
}

#[cfg(test)]
thread_local! {
    /// How many times [`look`] went to the disk on this thread: a test on a current-thread
    /// runtime tells a read on the async thread from one in `spawn_blocking`.
    pub(crate) static LOOKS_HERE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The settings file of `plugin` under `folder`.
pub(crate) fn file_of(folder: &Path, plugin: &str) -> PathBuf {
    folder.join(SETTINGS_DIR).join(format!("{plugin}.json"))
}

/// Looks at the settings file of `plugin` in `folder` without reading it or following a link.
pub(crate) fn look(folder: Option<&Path>, plugin: &str) -> Seen {
    let Some(folder) = folder else {
        return Seen::NoFolder;
    };
    #[cfg(test)]
    LOOKS_HERE.with(|n| n.set(n.get() + 1));
    if let Err(why) = no_linked_folder(folder) {
        return match std::fs::symlink_metadata(folder) {
            Ok(_) => Seen::Unsafe(why),
            Err(_) => Seen::FolderGone,
        };
    }
    match std::fs::symlink_metadata(file_of(folder, plugin)) {
        Ok(m) => Seen::File(m.len(), m.modified().ok()),
        Err(_) if !folder.is_dir() => Seen::FolderGone,
        Err(_) => Seen::Absent,
    }
}

/// The text of the file seen as `seen`, `None` when there is none, or why it is ignored whole.
pub(crate) fn read(
    folder: Option<&Path>,
    plugin: &str,
    seen: &Seen,
) -> Result<Option<String>, String> {
    match (seen, folder) {
        (Seen::Unsafe(why), _) => Err(why.clone()),
        (Seen::File(..), Some(folder)) => {
            no_linked_folder(folder)?;
            read_capped(&file_of(folder, plugin)).map(Some)
        }
        _ => Ok(None),
    }
}

/// Replaces the settings file of `plugin` under `folder` with `text`, making its folders.
pub(crate) fn write(folder: &Path, plugin: &str, text: &str) -> io::Result<()> {
    no_linked_folder(folder).map_err(refused)?;
    let dir = folder.join(SETTINGS_DIR);
    std::fs::create_dir_all(&dir)?;
    // A link could have come while the folders were made.
    no_linked_folder(folder).map_err(refused)?;
    let temp = dir.join(format!(".{plugin}.json.{}.tmp", fresh_suffix()));
    let written = write_new(&temp, text.as_bytes())
        .and_then(|()| std::fs::rename(&temp, file_of(folder, plugin)));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// Deletes the settings file of `plugin` under `folder`; none there is fine.
pub(crate) fn remove(folder: &Path, plugin: &str) -> io::Result<()> {
    no_linked_folder(folder).map_err(refused)?;
    match std::fs::remove_file(file_of(folder, plugin)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Refuses `.papote` or `.papote/settings` under `folder` when it is a link or not a folder; a
/// level that does not exist yet is fine (a write makes it, as a real folder).
fn no_linked_folder(folder: &Path) -> Result<(), String> {
    let mut at = folder.to_path_buf();
    for part in SETTINGS_DIR.split('/') {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("cannot be reached: {e}")),
            Ok(m) if is_link(&m) => return Err(format!("is not read: {part} is a link")),
            Ok(m) if !m.is_dir() => return Err(format!("is not read: {part} is not a folder")),
            Ok(_) => {}
        }
    }
    Ok(())
}

/// The bytes of `path` as text: a regular file reached without a link, at most [`MAX_FILE`].
fn read_capped(path: &Path) -> Result<String, String> {
    let file = open_no_follow(path).map_err(|e| {
        if is_loop(&e) {
            "is a symbolic link".to_owned()
        } else {
            format!("cannot be read: {e}")
        }
    })?;
    let meta = file
        .metadata()
        .map_err(|e| format!("cannot be read: {e}"))?;
    if is_link(&meta) {
        return Err("is a symbolic link".to_owned());
    }
    if !meta.is_file() {
        return Err("is not a regular file".to_owned());
    }
    let too_large = || format!("is over {} KiB", MAX_FILE / 1024);
    if meta.len() > MAX_FILE {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot be read: {e}"))?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(too_large());
    }
    String::from_utf8(bytes).map_err(|_| "is not UTF-8 text".to_owned())
}

/// Opens `path` for reading without following a link at its end, nor waiting on a FIFO.
fn open_no_follow(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        /// Opens a reparse point itself rather than what it leads to.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(path)
}

/// Whether an open failed because the path is a link (`ELOOP` from `O_NOFOLLOW`).
fn is_loop(e: &io::Error) -> bool {
    #[cfg(unix)]
    {
        e.raw_os_error() == Some(libc::ELOOP)
    }
    #[cfg(not(unix))]
    {
        let _ = e;
        false
    }
}

/// Whether `meta` (not followed) is a link: on Windows any reparse point, a junction included.
fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// Creates `temp`, which must not exist (not even as a link), and writes `bytes` to disk.
fn write_new(temp: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A suffix no repository can guess ahead: std's per-process random hash keys, mixed with the
/// time. `create_new` keeps the write safe whatever the name; the randomness only keeps a planted
/// name from making every save fail.
fn fresh_suffix() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    hasher.write_u128(nanos);
    format!("{:016x}", hasher.finish())
}

/// A refusal of [`no_linked_folder`] as an IO error, for a write.
fn refused(why: String) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("the settings folder {why}"),
    )
}
