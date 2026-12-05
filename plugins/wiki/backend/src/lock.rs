//! The wiki's lock, `<folder>.lock` beside the index (`.papote/wiki.lock` by default): the file
//! every writer of the wiki takes before it writes, so that two never lose each other's change.
//! Inside Papote the runner hands this component one message at a time; the lock is for the
//! other writers of the same files: a second Papote window, an editor, a script (wiki: Wiki plugin ›
//! Safe writes). The clock is injected ([`Clock`]) so the five and thirty seconds are testable
//! without waiting.
//!
//! The lock is a file created with `create_new`, which the file system grants to one writer at a
//! time, and removed when the write ends. A writer that crashed leaves it behind: one older than
//! [`STALE_AFTER`] is taken over.

use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How old a lock may be before it is taken to be a crashed writer's. Every write is a few small
/// files, so a live one never holds it this long.
pub const STALE_AFTER: Duration = Duration::from_secs(30);

/// How long a writer waits for the lock before it gives up and says the wiki is busy.
pub const WAIT_AT_MOST: Duration = Duration::from_secs(5);

/// How often a waiting writer tries again.
pub const RETRY_EVERY: Duration = Duration::from_millis(50);

/// The time as the lock reads it: how long the wait has lasted, and a blocking sleep. The
/// component's is the runtime's own clock; a test's advances without waiting.
pub trait Clock {
    /// Time since some fixed point; only differences are used.
    fn now(&mut self) -> Duration;
    fn sleep(&mut self, duration: Duration);
}

/// The real clock: `std::time` and `std::thread::sleep`, which WASI's monotonic clock serves.
pub struct SystemClock {
    start: std::time::Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self {
            start: std::time::Instant::now(),
        }
    }
}

impl Clock for SystemClock {
    fn now(&mut self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// Why the lock was not taken.
#[derive(Debug)]
pub enum LockError {
    /// Another writer held it for all of [`WAIT_AT_MOST`].
    Busy,
    /// The lock file could not be made, read or removed: why, naming the file.
    Failed(String),
}

/// The lock, held until it is dropped, which removes the file.
#[derive(Debug)]
pub struct WikiLock {
    file: PathBuf,
}

impl Drop for WikiLock {
    fn drop(&mut self) {
        match std::fs::remove_file(&self.file) {
            // The log; a lock left behind is taken over once stale.
            Err(error) if error.kind() != ErrorKind::NotFound => eprintln!("wiki: failed to remove {}: {error}", self.file.display()),
            _ => {}
        }
    }
}

/// Takes the lock `file`, waiting for another writer to finish.
pub fn take(file: &Path, clock: &mut dyn Clock) -> Result<WikiLock, LockError> {
    let deadline = clock.now() + WAIT_AT_MOST;
    loop {
        match try_create(file) {
            Ok(()) => return Ok(WikiLock { file: file.to_path_buf() }),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(LockError::Failed(format!("failed to take {}: {error}", file.display()))),
        }
        if is_stale(file) {
            match std::fs::remove_file(file) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    return Err(LockError::Failed(format!("failed to take over the stale {}: {error}", file.display())));
                }
                _ => continue,
            }
        }
        if clock.now() >= deadline {
            return Err(LockError::Busy);
        }
        clock.sleep(RETRY_EVERY);
    }
}

/// Creates the lock file, failing with `AlreadyExists` when another writer has it. It holds a
/// note for a person who finds one left behind (a component has no process id to write).
fn try_create(file: &Path) -> std::io::Result<()> {
    let mut created = std::fs::OpenOptions::new().write(true).create_new(true).open(file)?;
    // The file's existence is the lock; what it says is only a note.
    let _ = writeln!(created, "papote wiki plugin");
    Ok(())
}

/// Whether the lock file was last written more than [`STALE_AFTER`] ago. A lock that cannot be
/// looked at (it went between two calls) is not stale: the next try creates it.
fn is_stale(file: &Path) -> bool {
    std::fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age > STALE_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{FakeClock, TempDir};

    #[test]
    fn the_lock_file_is_there_while_held_and_gone_after() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");

        let lock = take(&file, &mut FakeClock::default()).expect("free");
        assert!(file.exists());
        drop(lock);

        assert!(!file.exists());
    }

    #[test]
    fn a_lock_held_past_five_seconds_is_busy() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        let _held = take(&file, &mut FakeClock::default()).expect("free");
        let mut clock = FakeClock::default();

        let second = take(&file, &mut clock);

        assert!(matches!(second, Err(LockError::Busy)), "got {second:?}");
        assert_eq!(clock.at, WAIT_AT_MOST, "tried every 50 ms for five seconds");
        assert_eq!(clock.slept, 100);
    }

    #[test]
    fn a_lock_older_than_thirty_seconds_is_taken_over() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        std::fs::write(&file, "1").expect("writable");
        std::fs::File::options()
            .write(true)
            .open(&file)
            .expect("there")
            .set_modified(SystemTime::now() - Duration::from_secs(31))
            .expect("settable");

        let lock = take(&file, &mut FakeClock::default());

        assert!(lock.is_ok(), "got {lock:?}");
    }

    #[test]
    fn a_missing_folder_fails_saying_which_file() {
        let dir = TempDir::new();
        let missing = dir.path().join("gone").join("wiki.lock");

        let Err(LockError::Failed(error)) = take(&missing, &mut FakeClock::default()) else {
            panic!("expected a failure");
        };

        assert!(error.contains("wiki.lock"), "got {error}");
    }
}
