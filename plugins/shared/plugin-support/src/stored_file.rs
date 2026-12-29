//! A plugin's JSON file in the workspace, kept by one writer: read up to a size cap, with the
//! version of what was read, and written whole through a temporary file renamed over it. What the
//! text means, and what is said of it, stays each plugin's.

use papote_plugin_sdk::{ids::new_id, version_of};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

/// What reading the file found.
#[derive(Debug, PartialEq)]
pub enum Content {
    /// No file yet.
    Missing,
    /// The file's UTF-8 text, at most [`MAX_FILE`] bytes, with its version.
    Text { text: String, version: String },
    /// It cannot be used as text: why, for the person.
    Unreadable { reason: String, version: String },
}

/// The most bytes [`read_text`] reads: a larger file is [`Content::Unreadable`].
pub const MAX_FILE: u64 = 1024 * 1024;

/// Reads the file at `path`, up to [`MAX_FILE`] bytes; `shown` names it in the errors. An I/O
/// failure other than a missing file is an error.
pub fn read_text(path: &Path, shown: &str) -> Result<Content, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Content::Missing),
        Err(e) => return Err(format!("could not open {shown}: {e}")),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).map_err(|e| format!("could not read {shown}: {e}"))?;
    let version = version_of(&bytes);
    if bytes.len() as u64 > MAX_FILE {
        return Ok(Content::Unreadable { reason: "it is larger than 1 MiB".into(), version });
    }
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Content::Text { text, version },
        Err(_) => Content::Unreadable { reason: "it is not UTF-8 text".into(), version },
    })
}

/// Whether `name` is a temporary file of a write of `file` in its folder (`.<file>.<id>.tmp`).
pub fn is_temp_of(name: &str, file: &str) -> bool {
    name.strip_prefix('.').and_then(|n| n.strip_prefix(file)).is_some_and(|rest| rest.starts_with('.') && rest.ends_with(".tmp"))
}

/// Writes `bytes` as the whole of `dir/file`: into a temporary file beside it, renamed over it, so
/// a reader never sees it half written. The temporary files a killed write of that file left are
/// removed first: there is one writer, one message at a time, so any that exists is stale.
pub fn replace(dir: &Path, file: &str, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if is_temp_of(&e.file_name().to_string_lossy(), file) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let temp = dir.join(format!(".{file}.{}.tmp", new_id("w")));
    let written = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        f.write_all(bytes.as_ref())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temp, dir.join(file))
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests;
