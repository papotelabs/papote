//! `.papote/dashboard/dashboards.json` in the workspace folder (wiki: Dashboard plugin ›
//! Storage). The grant pre-opens that folder as `/workspace/.papote/dashboard`. One writer (this
//! backend, one message at a time); a write goes through a temporary file renamed over the file;
//! its version is a hash of the content, never a counter kept in the file. A file that cannot be
//! read is never written over.

use crate::model::{self, Book, Unreadable};
use papote_plugin_sdk::version_of;
use papote_plugin_support::stored_file::{self, Content, replace};
use std::path::{Path, PathBuf};

pub const FILE: &str = "dashboards.json";
/// The file is read up to this size (as the settings file is).
pub const MAX_FILE: u64 = stored_file::MAX_FILE;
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
        let (text, version) = match stored_file::read_text(&self.path(), &format!(".papote/dashboard/{FILE}"))? {
            Content::Missing => return Ok(Loaded::Missing),
            Content::Unreadable { reason, version } => return Ok(Loaded::Unreadable { reason, version }),
            Content::Text { text, version } => (text, version),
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
