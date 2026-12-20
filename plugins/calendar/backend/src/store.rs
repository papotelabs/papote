//! `.papote/calendar/events.json` in the workspace folder. The grant (`files.write` on
//! `${workspace}/.papote/calendar`) pre-opens that folder as `/workspace/.papote/calendar`, and
//! the runner creates it when it is missing. One writer (this backend, one message at a time); a
//! write goes through a temporary file renamed over the file; the version is a hash of the
//! content. A file that cannot be read is never written over.

use crate::book::{self, Book, Unreadable};
use papote_plugin_sdk::{ids::new_id, version_of};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

pub const FILE: &str = "events.json";
/// The file as the person knows it, for messages.
pub const SHOWN: &str = ".papote/calendar/events.json";
/// The file is read up to this size.
pub const MAX_FILE: u64 = 1024 * 1024;
/// The version of a missing file.
pub const NO_FILE: &str = "";

/// What reading the file found.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    /// No file yet: an empty calendar.
    Missing,
    Read {
        book: Book,
        version: String,
    },
    /// It cannot be used: why, for the person.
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

    /// Reads the file. An I/O failure other than a missing file is an error.
    pub fn load(&self) -> Result<Loaded, String> {
        let f = match std::fs::File::open(self.dir.join(FILE)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Loaded::Missing),
            Err(e) => return Err(format!("could not open {SHOWN}: {e}")),
        };
        let mut bytes = Vec::new();
        f.take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("could not read {SHOWN}: {e}"))?;
        let version = version_of(&bytes);
        if bytes.len() as u64 > MAX_FILE {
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
        Ok(match book::parse(&text) {
            Ok(book) => Loaded::Read { book, version },
            Err(Unreadable::Invalid(reason)) => Loaded::Unreadable { reason, version },
            Err(Unreadable::Newer(n)) => Loaded::Unreadable {
                reason: format!("it was written by a newer version of the Calendar plugin (format {n})"),
                version,
            },
        })
    }

    /// The calendar to change: an empty one when there is no file; an error when the file
    /// cannot be read, so it is never written over.
    pub fn load_for_change(&self) -> Result<Book, String> {
        match self.load()? {
            Loaded::Missing => Ok(Book::default()),
            Loaded::Read { book, .. } => Ok(book),
            Loaded::Unreadable { reason, .. } => Err(format!("{SHOWN} cannot be read, so it is left as it is: {reason}. Fix or remove it.")),
        }
    }

    /// Writes `book`, answering the new version. Refused when its text is past [`MAX_FILE`].
    pub fn save(&self, book: &Book) -> Result<String, String> {
        let text = book.to_text();
        if text.len() as u64 > MAX_FILE {
            return Err(format!("{SHOWN} would be larger than 1 MiB; remove some events or shorten their notes"));
        }
        replace(&self.dir, FILE, &text).map_err(|e| format!("could not write {SHOWN}: {e}"))?;
        Ok(version_of(text.as_bytes()))
    }
}

/// Whether `name` is a temporary file of a write of `file` (`.<file>.<id>.tmp`).
fn is_temp_of(name: &str, file: &str) -> bool {
    name.strip_prefix('.')
        .and_then(|n| n.strip_prefix(file))
        .is_some_and(|rest| rest.starts_with('.') && rest.ends_with(".tmp"))
}

/// Writes `text` as the whole of `dir/file` through a temporary file renamed over it. Temporary
/// files a killed write left are removed first: there is one writer, so any that exists is stale.
fn replace(dir: &Path, file: &str, text: &str) -> std::io::Result<()> {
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

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
