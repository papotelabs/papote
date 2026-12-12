//! One server per data folder: an exclusive OS lock on `<data>/papote.lock`, taken before the
//! database opens and held for the life of the process.
//!
//! Without it two servers could open the same folder (two hosted containers on one volume, two
//! desktop instances). Each writes the same database and secrets, and a migration that fails
//! restores its snapshot by replacing `papote.db` and deleting its `-wal`, which loses what the
//! other process writes. The lock is advisory (`flock` on Unix, `LockFileEx` on Windows), and
//! the OS releases it when the process ends however it ends, so a crash never leaves a stale
//! lock. The file holds nothing; only its lock matters.
//!
//! A server that has just been told to stop (the desktop app restarting its sidecar, an update)
//! may still hold the lock for a moment, so [`acquire_within`] waits a little before refusing.

use fs4::TryLockError;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The lock file's name in the data folder.
pub const FILE_NAME: &str = "papote.lock";

/// How long a start waits for another server to release the folder before refusing: longer
/// than the desktop app's grace for a stopping sidecar to exit after being killed.
pub const WAIT: Duration = Duration::from_secs(5);

/// How often the lock is tried again while waiting.
const RETRY: Duration = Duration::from_millis(100);

/// The data folder's lock, held while this value lives (the OS releases it when the file
/// closes, or when the process ends).
#[derive(Debug)]
pub struct DataLock {
    _file: File,
    path: PathBuf,
}

impl DataLock {
    /// The lock file.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Why the data folder could not be locked.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another process holds the lock: another Papote server uses this data folder.
    #[error(
        "another Papote server is using the data folder {} (it holds {}). Stop it, or give \
         this one another data folder.",
        folder.display(),
        lock.display()
    )]
    Held {
        /// The data folder.
        folder: PathBuf,
        /// Its lock file.
        lock: PathBuf,
    },
    /// The lock file could not be created or locked.
    #[error("the lock file {} cannot be used ({source}).", lock.display())]
    Io {
        /// The lock file.
        lock: PathBuf,
        /// What the OS said.
        source: std::io::Error,
    },
}

/// Locks `folder` (which must exist), or says why not, at once.
pub fn acquire(folder: &Path) -> Result<DataLock, LockError> {
    let path = folder.join(FILE_NAME);
    let io = |source| LockError::Io {
        lock: path.clone(),
        source,
    };
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&path).map_err(io)?;
    // Called through the trait by name: std's own `File::try_lock` (Rust 1.89) would otherwise
    // take precedence on a newer toolchain, with another error type.
    match fs4::FileExt::try_lock(&file) {
        Ok(()) => Ok(DataLock { _file: file, path }),
        Err(TryLockError::WouldBlock) => Err(LockError::Held {
            folder: folder.to_path_buf(),
            lock: path,
        }),
        Err(TryLockError::Error(e)) => Err(io(e)),
    }
}

/// [`acquire`], trying again for up to `wait` while another process holds the lock.
/// Blocking: run it off the async threads.
pub fn acquire_within(folder: &Path, wait: Duration) -> Result<DataLock, LockError> {
    let start = Instant::now();
    loop {
        match acquire(folder) {
            Err(LockError::Held { .. }) if start.elapsed() < wait => std::thread::sleep(RETRY),
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_lock_on_the_same_folder_is_refused_until_the_first_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let first = acquire(dir.path()).unwrap();
        assert_eq!(first.path(), dir.path().join(FILE_NAME));
        let refused = acquire(dir.path()).unwrap_err();
        assert!(matches!(refused, LockError::Held { .. }), "{refused:?}");
        let said = refused.to_string();
        assert!(said.contains("another Papote server"), "{said}");
        drop(first);
        drop(acquire(dir.path()).unwrap());
    }

    #[test]
    fn a_wait_gets_the_lock_once_the_other_holder_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let first = acquire(dir.path()).unwrap();
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        let started = Instant::now();
        let second = acquire_within(dir.path(), Duration::from_secs(5)).unwrap();
        assert!(started.elapsed() >= Duration::from_millis(200));
        releaser.join().unwrap();
        drop(second);
    }

    #[test]
    fn a_wait_gives_up_while_the_other_holds_on() {
        let dir = tempfile::tempdir().unwrap();
        let _first = acquire(dir.path()).unwrap();
        let refused = acquire_within(dir.path(), Duration::from_millis(250)).unwrap_err();
        assert!(matches!(refused, LockError::Held { .. }), "{refused:?}");
    }

    #[test]
    fn other_folders_are_not_held() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let _a = acquire(a.path()).unwrap();
        drop(acquire(b.path()).unwrap());
    }

    #[test]
    fn a_missing_folder_is_an_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = acquire(&dir.path().join("missing")).unwrap_err();
        assert!(matches!(err, LockError::Io { .. }), "{err:?}");
    }
}
