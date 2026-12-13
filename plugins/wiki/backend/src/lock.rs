//! The wiki's lock, `<folder>.lock` beside the index (`.papote/wiki.lock` by default): the file
//! every writer of the wiki takes before it writes, so that two never lose each other's change.
//! Inside Papote the runner hands this component one message at a time; the lock is for the
//! other writers of the same files: a second Papote window, another copy of the plugin (wiki: Wiki
//! plugin › Safe writes). A writer that does not take it (an agent's `files.write`, an editor) is
//! caught by the store instead, which checks each file is as it read it before replacing it. The
//! clock is injected ([`Clock`]) so the five and thirty seconds are testable without waiting.
//!
//! The lock is a file created with `create_new`, which the file system grants to one writer at a
//! time, holding the writer's token; it is removed when the write ends, by its writer only. A
//! writer that crashed leaves it behind: one older than [`STALE_AFTER`] is taken over, by one
//! waiter at a time, the one that creates `<folder>.lock.takeover` ([`take_over`]).

use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How old a lock may be before it is taken to be a crashed writer's. Every write is a few small
/// files, so a live one never holds it this long.
pub(crate) const STALE_AFTER: Duration = Duration::from_secs(30);

/// How long a writer waits for the lock before it gives up and says the wiki is busy.
pub(crate) const WAIT_AT_MOST: Duration = Duration::from_secs(5);

/// How often a waiting writer tries again.
pub(crate) const RETRY_EVERY: Duration = Duration::from_millis(50);

/// The time as the lock reads it: how long the wait has lasted, and a blocking sleep. The
/// component's is the runtime's own clock; a test's advances without waiting.
pub trait Clock {
    /// Time since some fixed point; only differences are used.
    fn now(&mut self) -> Duration;
    fn sleep(&mut self, duration: Duration);
}

/// The real clock: `std::time` and `std::thread::sleep`, which WASI's monotonic clock serves.
// Made only by the component's entry (lib.rs, wasm32) and the tests: unused in a native library build.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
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
pub(crate) enum LockError {
    /// Another writer held it for all of [`WAIT_AT_MOST`].
    Busy,
    /// The lock file could not be made, read or removed: why, naming the file.
    Failed(String),
}

/// The lock, held until it is dropped, which removes the file if it is still this writer's.
#[derive(Debug)]
pub(crate) struct WikiLock {
    file: PathBuf,
    /// What the file holds while it is this writer's: a note and the writer's token.
    note: String,
}

impl Drop for WikiLock {
    fn drop(&mut self) {
        match std::fs::read_to_string(&self.file) {
            Ok(held) if held == self.note => {
                if let Err(error) = std::fs::remove_file(&self.file) {
                    // The log; a lock left behind is taken over once stale.
                    eprintln!("wiki: failed to remove {}: {error}", self.file.display());
                }
            }
            // Another writer took it over (this one held it past STALE_AFTER): it is theirs now.
            Ok(_) => eprintln!("wiki: {} was taken over by another writer; left to it", self.file.display()),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => eprintln!("wiki: failed to read {}: {error}", self.file.display()),
        }
    }
}

/// Takes the lock `file` for the writer `token` (unique to this write), waiting for another
/// writer to finish.
pub(crate) fn take(file: &Path, clock: &mut dyn Clock, token: &str) -> Result<WikiLock, LockError> {
    let note = format!("papote wiki plugin {token}\n");
    let deadline = clock.now() + WAIT_AT_MOST;
    // On Windows, a lock its writer is removing ("delete pending") refuses a new one with
    // access denied for a moment: waited for as a held lock, said as the error if it lasts.
    loop {
        let denied = match try_create(file, &note) {
            Ok(()) => {
                return Ok(WikiLock {
                    file: file.to_path_buf(),
                    note,
                });
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => None,
            Err(error) if error.kind() == ErrorKind::PermissionDenied => Some(error),
            Err(error) => return Err(LockError::Failed(format!("failed to take {}: {error}", file.display()))),
        };
        if is_stale(file) && take_over(file)? {
            continue;
        }
        if clock.now() >= deadline {
            return Err(match denied {
                Some(error) => LockError::Failed(format!("failed to take {}: {error}", file.display())),
                None => LockError::Busy,
            });
        }
        clock.sleep(RETRY_EVERY);
    }
}

/// Creates the lock file holding `note`, failing with `AlreadyExists` when another writer has it.
/// The note names the plugin for a person who finds one left behind (a component has no process
/// id to write) and the writer's token, by which it knows the lock is still its own.
fn try_create(file: &Path, note: &str) -> std::io::Result<()> {
    let mut created = std::fs::OpenOptions::new().write(true).create_new(true).open(file)?;
    if let Err(error) = created.write_all(note.as_bytes()) {
        drop(created);
        let _ = std::fs::remove_file(file);
        return Err(error);
    }
    Ok(())
}

/// Removes the stale lock `file`, as one waiter at a time: the one that creates the takeover file
/// beside it, exclusively, and finds the lock still stale once it has it. Two waiters that both
/// saw the lock stale therefore never both remove it, nor the fresh lock the first one then made.
/// `true` when the stale lock is gone and the lock may be tried again.
///
/// A takeover file is there for no longer than a removal; one older than [`STALE_AFTER`] is a
/// crashed waiter's, and is removed for the next try.
fn take_over(file: &Path) -> Result<bool, LockError> {
    let mut name = file.as_os_str().to_owned();
    name.push(".takeover");
    let takeover = PathBuf::from(name);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&takeover) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if is_stale(&takeover) {
                let _ = std::fs::remove_file(&takeover);
            }
            return Ok(false);
        }
        Err(error) => return Err(LockError::Failed(format!("failed to take over {}: {error}", file.display()))),
    }
    let removed = if is_stale(file) {
        match std::fs::remove_file(file) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(true),
            Err(error) => Err(LockError::Failed(format!("failed to take over the stale {}: {error}", file.display()))),
        }
    } else {
        Ok(false)
    };
    if let Err(error) = std::fs::remove_file(&takeover) {
        eprintln!("wiki: failed to remove {}: {error}", takeover.display());
    }
    removed
}

/// Whether `file` was last written more than [`STALE_AFTER`] ago. A file that cannot be looked
/// at (it went between two calls) is not stale: the next try creates it.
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

    /// Writes `text` to `file` and dates it `age` ago.
    fn left_behind(file: &Path, text: &str, age: Duration) {
        std::fs::write(file, text).expect("writable");
        std::fs::File::options()
            .write(true)
            .open(file)
            .expect("there")
            .set_modified(SystemTime::now() - age)
            .expect("settable");
    }

    #[test]
    fn the_lock_file_is_there_while_held_and_gone_after() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");

        let lock = take(&file, &mut FakeClock::default(), "a").expect("free");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "papote wiki plugin a\n");
        drop(lock);

        assert!(!file.exists());
    }

    #[test]
    fn a_lock_held_past_five_seconds_is_busy() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        let _held = take(&file, &mut FakeClock::default(), "a").expect("free");
        let mut clock = FakeClock::default();

        let second = take(&file, &mut clock, "b");

        assert!(matches!(second, Err(LockError::Busy)), "got {second:?}");
        assert_eq!(clock.at, WAIT_AT_MOST, "tried every 50 ms for five seconds");
        assert_eq!(clock.slept, 100);
    }

    #[test]
    fn a_lock_older_than_thirty_seconds_is_taken_over() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        left_behind(&file, "papote wiki plugin crashed\n", Duration::from_secs(31));

        let lock = take(&file, &mut FakeClock::default(), "a");

        assert!(lock.is_ok(), "got {lock:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "papote wiki plugin a\n");
        assert!(!dir.path().join("wiki.lock.takeover").exists(), "the takeover file goes once done");
    }

    #[test]
    fn a_stale_lock_another_waiter_is_taking_over_is_left_to_it() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        left_behind(&file, "papote wiki plugin crashed\n", Duration::from_secs(31));
        // The other waiter is between its takeover file and its own lock.
        std::fs::write(dir.path().join("wiki.lock.takeover"), "").unwrap();

        let second = take(&file, &mut FakeClock::default(), "b");

        assert!(matches!(second, Err(LockError::Busy)), "got {second:?}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "papote wiki plugin crashed\n",
            "not removed under the other waiter"
        );
    }

    #[test]
    fn a_takeover_finding_the_lock_fresh_again_leaves_it() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        // A waiter saw the crashed writer's lock stale; meanwhile another took it over and holds it.
        let _held = take(&file, &mut FakeClock::default(), "a").expect("free");

        assert!(!take_over(&file).expect("no failure"));

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "papote wiki plugin a\n");
    }

    #[test]
    fn a_takeover_file_left_by_a_crashed_waiter_goes_once_stale() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        left_behind(&file, "papote wiki plugin crashed\n", Duration::from_secs(31));
        left_behind(&dir.path().join("wiki.lock.takeover"), "", Duration::from_secs(31));

        let lock = take(&file, &mut FakeClock::default(), "a");

        assert!(lock.is_ok(), "got {lock:?}");
    }

    #[test]
    fn a_writer_whose_lock_was_taken_over_leaves_the_new_one() {
        let dir = TempDir::new();
        let file = dir.path().join("wiki.lock");
        let first = take(&file, &mut FakeClock::default(), "a").expect("free");
        // It held the lock past thirty seconds; another writer took it over.
        std::fs::write(&file, "papote wiki plugin b\n").unwrap();

        drop(first);

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "papote wiki plugin b\n");
    }

    #[test]
    fn a_missing_folder_fails_saying_which_file() {
        let dir = TempDir::new();
        let missing = dir.path().join("gone").join("wiki.lock");

        let Err(LockError::Failed(error)) = take(&missing, &mut FakeClock::default(), "a") else {
            panic!("expected a failure");
        };

        assert!(error.contains("wiki.lock"), "got {error}");
    }
}
