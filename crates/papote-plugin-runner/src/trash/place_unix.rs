//! [`Folder`] on Unix: an open folder, and every name made, opened or removed relative to it
//! (`mkdirat`, `openat` with `O_NOFOLLOW`, `linkat`, `unlinkat`), so that renaming a folder on
//! the way or swapping a link in for it redirects nothing.

#![allow(unsafe_code)] // reason: libc's `*at` calls, which std has no safe form of.

use std::ffi::{CString, OsStr};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// A folder held open; names are made in it through its descriptor, never its path.
pub(in crate::trash) struct Folder(OwnedFd);

/// `text` for a C call; a name holding a NUL names nothing that can be made.
fn c_text(text: &OsStr) -> io::Result<CString> {
    CString::new(text.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a name holding a NUL"))
}

/// The descriptor a C call answered, or its error.
fn answered(result: libc::c_int) -> io::Result<libc::c_int> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

impl Folder {
    /// The folder `held` opened (already checked to be the one at its path, which this side
    /// does not need).
    pub(in crate::trash) fn root(held: File, _path: &Path) -> Self {
        Self(OwnedFd::from(held))
    }

    /// Opens the folder `name` here as itself: refused when it is a link (`O_NOFOLLOW`) or not
    /// a folder (`O_DIRECTORY`).
    pub(in crate::trash) fn open_dir(&self, name: &OsStr) -> io::Result<Self> {
        let name = c_text(name)?;
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: the descriptor is open for as long as `self`, and `name` is a valid C string
        // that outlives the call.
        let fd = answered(unsafe { libc::openat(self.0.as_raw_fd(), name.as_ptr(), flags) })?;
        // SAFETY: `fd` was just returned by `openat` and nothing else owns it.
        Ok(Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// Makes the folder `name` here, new, and opens it as itself.
    pub(in crate::trash) fn make_dir(&self, name: &OsStr) -> io::Result<Self> {
        let text = c_text(name)?;
        // SAFETY: as in `open_dir`.
        answered(unsafe { libc::mkdirat(self.0.as_raw_fd(), text.as_ptr(), 0o777) })?;
        self.open_dir(name)
    }

    /// Makes the file `name` here, new (`O_EXCL`: fails when anything, a link included, is
    /// there), open for writing.
    pub(in crate::trash) fn make_file(&self, name: &OsStr) -> io::Result<File> {
        let name = c_text(name)?;
        let flags =
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let mode: libc::c_uint = 0o666;
        // SAFETY: as in `open_dir`; `mode` is the variadic argument `O_CREAT` reads.
        let fd = answered(unsafe { libc::openat(self.0.as_raw_fd(), name.as_ptr(), flags, mode) })?;
        // SAFETY: `fd` was just returned by `openat` and nothing else owns it.
        Ok(File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// Gives the file `from` (a path of the runner's own folder) the new name `name` here; fails
    /// when the name is taken. `from` is not followed when it is a link.
    pub(in crate::trash) fn link(&self, from: &Path, name: &OsStr) -> io::Result<()> {
        let (from, name) = (c_text(from.as_os_str())?, c_text(name)?);
        // SAFETY: as in `open_dir`, for both names; `AT_FDCWD` reads `from` as `std::fs` would.
        let linked = unsafe {
            libc::linkat(
                libc::AT_FDCWD,
                from.as_ptr(),
                self.0.as_raw_fd(),
                name.as_ptr(),
                0,
            )
        };
        answered(linked).map(drop)
    }

    /// Removes the file, or the empty folder, `name` here (a link itself, never what it points
    /// at: `unlinkat` does not follow the last name).
    pub(in crate::trash) fn remove(&self, name: &OsStr, dir: bool) -> io::Result<()> {
        let name = c_text(name)?;
        let flags = if dir { libc::AT_REMOVEDIR } else { 0 };
        // SAFETY: as in `open_dir`.
        answered(unsafe { libc::unlinkat(self.0.as_raw_fd(), name.as_ptr(), flags) }).map(drop)
    }
}
