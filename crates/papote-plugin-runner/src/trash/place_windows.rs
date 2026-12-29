//! [`Folder`] on Windows: a folder held open without `FILE_SHARE_DELETE`, so that neither it nor
//! a folder above it can be renamed, removed or replaced by a junction while it is held, and its
//! path keeps leading to it. A name is made under that path, never replacing what is there.

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Needed to open a folder.
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// Opens a junction or a link as itself, never what it points at.
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// Others may read and write in it, never rename nor remove it.
const FILE_SHARE_READ_WRITE: u32 = 0x1 | 0x2;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// A folder held open, and its path, which leads to it while it is held.
pub(in crate::trash) struct Folder {
    path: PathBuf,
    _held: File,
}

impl Folder {
    /// The folder held at `path` (already checked to be the folder `held` opened).
    pub(in crate::trash) fn root(held: File, path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            _held: held,
        }
    }

    /// Opens `path` as itself and holds it; refused when it is a junction, a link or not a
    /// folder.
    fn hold(path: PathBuf) -> io::Result<Self> {
        let held = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ_WRITE)
            .open(&path)?;
        let meta = held.metadata()?;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !meta.is_dir() {
            return Err(io::Error::other("a link where a folder was made"));
        }
        Ok(Self { path, _held: held })
    }

    /// Makes the folder `name` here, new, and holds it.
    pub(in crate::trash) fn make_dir(&self, name: &OsStr) -> io::Result<Self> {
        let path = self.path.join(name);
        std::fs::create_dir(&path)?;
        Self::hold(path)
    }

    /// Holds the folder `name` here, never through a junction or a link.
    pub(in crate::trash) fn open_dir(&self, name: &OsStr) -> io::Result<Self> {
        Self::hold(self.path.join(name))
    }

    /// Makes the file `name` here, new (`CREATE_NEW`: fails when anything, a link included, is
    /// there), open for writing.
    pub(in crate::trash) fn make_file(&self, name: &OsStr) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.path.join(name))
    }

    /// Gives the file `from` the new name `name` here; fails when the name is taken.
    pub(in crate::trash) fn link(&self, from: &Path, name: &OsStr) -> io::Result<()> {
        std::fs::hard_link(from, self.path.join(name))
    }

    /// Removes the file, or the empty folder, `name` here (a link or junction itself, never
    /// what it points at). A folder must not be held any more.
    pub(in crate::trash) fn remove(&self, name: &OsStr, dir: bool) -> io::Result<()> {
        let path = self.path.join(name);
        if dir {
            std::fs::remove_dir(path)
        } else {
            std::fs::remove_file(path)
        }
    }
}
