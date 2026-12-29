//! `.papote/calendar/events.json` in the workspace folder. The grant (`files.write` on
//! `${workspace}/.papote/calendar`) pre-opens that folder as `/workspace/.papote/calendar`, and
//! the runner creates it when it is missing. One writer (this backend, one message at a time); a
//! write goes through a temporary file renamed over the file; the version is a hash of the
//! content. A file that cannot be read is never written over.

use crate::book::{self, Book, Unreadable};
use papote_plugin_sdk::version_of;
use papote_plugin_support::stored_file::{self, Content, replace};
use std::path::PathBuf;

pub const FILE: &str = "events.json";
/// The file as the person knows it, for messages.
pub const SHOWN: &str = ".papote/calendar/events.json";
/// The file is read up to this size.
pub const MAX_FILE: u64 = stored_file::MAX_FILE;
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
        let (text, version) = match stored_file::read_text(&self.dir.join(FILE), SHOWN)? {
            Content::Missing => return Ok(Loaded::Missing),
            Content::Unreadable { reason, version } => return Ok(Loaded::Unreadable { reason, version }),
            Content::Text { text, version } => (text, version),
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

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
