//! The texts of recent versions, for `editor.changes` (wiki: Code editor widget › The document,
//! "`.changes { path, base }`: what turns the `base` text into the disk text now"; As built:
//! stage E3, "it must keep the text of recent versions").
//!
//! The editor's base is a version Files answered (an `open`, a `save`, a `changes`); to say what
//! changed since, Files needs that version's text. Each is kept as the editor holds it (`\n`
//! line ends, no BOM), in a file named by the version under the plugin's own data folder
//! (`/data/bases` in the component), so a restart of the component keeps them. A version is a
//! hash of the content, so one text serves every path that has it. At most [`KEPT`] texts and
//! [`KEPT_BYTES`] bytes are kept, the oldest dropped first; an unknown base answers `None` and
//! the widget reads the file again.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Texts kept at most.
pub const KEPT: usize = 64;

/// Bytes kept at most, all texts together.
pub const KEPT_BYTES: u64 = 64 * 1024 * 1024;

/// The texts kept, in `dir`.
#[derive(Debug, Clone)]
pub struct Bases {
    dir: PathBuf,
}

/// A version as Files writes it: 12 lowercase hex digits (so it is safe as a file name).
fn valid(version: &str) -> bool {
    version.len() == 12 && version.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Bases {
    pub fn new(dir: impl Into<PathBuf>) -> Bases {
        Bases { dir: dir.into() }
    }

    fn file(&self, version: &str) -> PathBuf {
        self.dir.join(format!("{version}.txt"))
    }

    /// Keeps the editor's text of `version`. A failure is logged, never an error: without it the
    /// next `changes` answers `reload`.
    pub fn keep(&self, version: &str, text: &str) {
        if !valid(version) || (text.len() as u64) > KEPT_BYTES {
            return;
        }
        let path = self.file(version);
        if path.exists() {
            // In use again: the newest, so the last to go.
            let touched = std::fs::File::options().write(true).open(&path).and_then(|f| f.set_modified(SystemTime::now()));
            if let Err(e) = touched {
                eprintln!("files: could not mark the text of {version} as used: {e}");
            }
            return;
        }
        let written = std::fs::create_dir_all(&self.dir).and_then(|()| crate::workspace::write_atomic(&path, text.as_bytes()));
        if let Err(e) = written {
            eprintln!("files: could not keep the text of {version}: {e}");
            return;
        }
        self.trim();
    }

    /// The editor's text of `version`, if kept.
    pub fn get(&self, version: &str) -> Option<String> {
        if !valid(version) {
            return None;
        }
        std::fs::read_to_string(self.file(version)).ok()
    }

    /// Drops the oldest texts past [`KEPT`] or [`KEPT_BYTES`].
    fn trim(&self) {
        trim_dir(&self.dir, KEPT, KEPT_BYTES);
    }
}

/// Drops the oldest files of `dir` (by the time each was last written) past `kept` files or
/// `kept_bytes` bytes, all together. A folder that cannot be listed keeps what it has.
pub fn trim_dir(dir: &Path, kept: usize, kept_bytes: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            meta.is_file()
                .then(|| (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len(), e.path()))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut bytes = 0u64;
    for (i, (_, len, path)) in files.iter().enumerate() {
        bytes += len;
        if i >= kept || bytes > kept_bytes {
            remove(path);
        }
    }
}

fn remove(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        eprintln!("files: could not drop {}: {e}", path.display());
    }
}
