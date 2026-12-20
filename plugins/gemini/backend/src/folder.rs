//! The Gemini CLI's folder (`~/.gemini`, granted read-only as `/roots/.gemini`): a file read
//! whole, at most a size, or only checked for being there. A file name is one plain name of
//! the folder, never a path: the backend names its files itself.

use std::io::ErrorKind;
use std::path::PathBuf;

pub struct Folder {
    root: PathBuf,
}

impl Folder {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Folder { root: root.into() }
    }

    fn path(&self, name: &str) -> Result<PathBuf, String> {
        let plain =
            !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':']);
        if !plain {
            return Err(format!(
                "{name:?} is not a file name of the Gemini CLI's folder"
            ));
        }
        Ok(self.root.join(name))
    }

    /// The file's bytes; `None` when it is not there. A file larger than `max`, or a folder,
    /// is refused with a reason.
    pub fn read(&self, name: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
        let path = self.path(name)?;
        let meta = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("~/.gemini/{name} cannot be read ({e})")),
        };
        if !meta.is_file() {
            return Err(format!("~/.gemini/{name} is not a file"));
        }
        if meta.len() > max {
            return Err(format!(
                "~/.gemini/{name} is larger than {} KB: not read",
                max / 1024
            ));
        }
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("~/.gemini/{name} cannot be read ({e})")),
        }
    }

    /// Whether the file is there, without reading it.
    pub fn is_file(&self, name: &str) -> Result<bool, String> {
        let path = self.path(name)?;
        match std::fs::metadata(&path) {
            Ok(m) => Ok(m.is_file()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("~/.gemini/{name} cannot be checked ({e})")),
        }
    }
}
