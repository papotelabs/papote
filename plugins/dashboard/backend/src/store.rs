//! `.papote/dashboard/dashboards.json` in the workspace folder (wiki: Dashboard plugin ›
//! Storage). The grant pre-opens that folder as `/workspace/.papote/dashboard`. One writer (this
//! backend, one message at a time); a write goes through a temporary file renamed over the file;
//! its version is a hash of the content, never a counter kept in the file. A file that cannot be
//! read is never written over.

use crate::model::{self, Book, Unreadable};
use papote_plugin_sdk::{ids::new_id, version_of};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

pub const FILE: &str = "dashboards.json";
/// The file is read up to this size (as the settings file is).
pub const MAX_FILE: u64 = 1024 * 1024;
/// The version of a missing file.
pub const NO_FILE: &str = "";

/// Whether a file of `len` bytes is past what [`Store::load`] reads: the reader and the writer
/// share this, so a save can never write a file the next read refuses.
pub fn too_large(len: usize) -> bool {
    len as u64 > MAX_FILE
}

/// What reading the file found.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    /// No file yet: the workspace shows [`Book::first`].
    Missing,
    Read {
        book: Book,
        version: String,
    },
    /// It cannot be used: why, for the person ("it is not valid JSON (…)").
    Unreadable {
        reason: String,
        version: String,
    },
}

impl Loaded {
    pub fn version(&self) -> &str {
        match self {
            Loaded::Missing => NO_FILE,
            Loaded::Read { version, .. } | Loaded::Unreadable { version, .. } => version,
        }
    }
}

/// The folder the file is in.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    /// Reads the file. An I/O failure other than a missing file is an error.
    pub fn load(&self) -> Result<Loaded, String> {
        let f = match std::fs::File::open(self.path()) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Loaded::Missing),
            Err(e) => return Err(format!("could not open .papote/dashboard/{FILE}: {e}")),
        };
        let mut bytes = Vec::new();
        f.take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("could not read .papote/dashboard/{FILE}: {e}"))?;
        let version = version_of(&bytes);
        if too_large(bytes.len()) {
            return Ok(Loaded::Unreadable {
                reason: "it is larger than 1 MiB".into(),
                version,
            });
        }
        let Ok(text) = String::from_utf8(bytes) else {
            return Ok(Loaded::Unreadable {
                reason: "it is not UTF-8 text".into(),
                version,
            });
        };
        Ok(match model::parse(&text) {
            Ok(book) => Loaded::Read { book, version },
            Err(Unreadable::Invalid(reason)) => Loaded::Unreadable { reason, version },
            Err(Unreadable::Newer(n)) => Loaded::Unreadable {
                reason: format!("it was written by a newer version of the Dashboard plugin (format {n})"),
                version,
            },
        })
    }

    /// The folder, for what is kept beside the file ([`crate::outputs`]).
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes `text` (a book's [`model::to_text`], already checked by the caller), by a temporary
    /// file renamed over the file; answers the new version.
    pub fn save(&self, text: &str) -> Result<String, String> {
        replace(&self.dir, FILE, text).map_err(|e| format!("could not write .papote/dashboard/{FILE}: {e}"))?;
        Ok(version_of(text.as_bytes()))
    }
}

/// Whether `name` is a temporary file of a write of `file` in its folder (`.<file>.<id>.tmp`).
pub(crate) fn is_temp_of(name: &str, file: &str) -> bool {
    name.strip_prefix('.')
        .and_then(|n| n.strip_prefix(file))
        .is_some_and(|rest| rest.starts_with('.') && rest.ends_with(".tmp"))
}

/// Writes `text` as the whole of `dir/file`: into a temporary file beside it, renamed over it, so
/// a reader never sees it half written. The temporary files a killed write of that file left are
/// removed first: there is one writer, one message at a time, so any that exists is stale.
pub(crate) fn replace(dir: &Path, file: &str, text: &str) -> std::io::Result<()> {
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
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temp, dir.join(file))
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}
