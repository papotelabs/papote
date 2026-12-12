//! Which profile folder an engine starts on: Papote's shared one, or a temporary one while
//! another browser holds the shared one.
//!
//! A Chromium profile folder serves one browser process at a time. A browser started on a
//! folder another one holds exits at once, its debugging channel never opened: the engine
//! cannot start. So when the shared profile is held (a headless browser left by a server that
//! died, another Papote server, the person's own browser started on that folder), the engine
//! starts on a new folder under [`temp_profiles_dir`] instead. No site is signed in there, and
//! the folder goes with its engine. Nothing is remembered: every start looks at the shared
//! profile again.
//!
//! **Held** is read twice, and only these two readings lead to a temporary profile:
//! - before the launch ([`held`]), where the browser's own lock can be read for sure (Windows).
//!   Starting a browser on a held folder is then avoided altogether: it may open `about:blank`
//!   in the browser that holds it, which may be one the person looks at;
//! - after it ([`falls_back`]): the browser exited before its channel opened with one of the
//!   two exit codes Chromium has for a held profile. That reading works on every platform, and
//!   whatever the lock said a moment before.
//!
//! A temporary profile is `<name>` with a lock file `<name>.lock` beside it, which the server
//! using the folder keeps locked (an OS file lock, released when that process ends, however it
//! ends). A folder whose lock can be taken is used by no engine: [`sweep`] removes it.

use crate::BrowserError;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// What `browser.open` says when its page runs on a temporary profile, for the agent and for
/// the person: the page works, but not as the shared profile's would.
pub const TEMPORARY_PROFILE_NOTICE: &str = "Papote's browser profile is in use by another \
    browser, so this page runs on a temporary profile: sites are not signed in, and nothing is \
    kept after it closes.";

/// The extension of a temporary profile's lock file.
const LOCK_EXTENSION: &str = "lock";
/// How many names are tried for a new temporary profile before giving up.
const NAME_TRIES: usize = 100;
/// How many times a temporary profile's removal is tried: the browser's helper processes let
/// go of its files a moment after the main one is gone.
const REMOVE_TRIES: usize = 30;
/// The pause between two tries.
const REMOVE_PAUSE: Duration = Duration::from_millis(100);

/// Where temporary profiles are made: `<data>/browser/temp-profiles`, beside the shared
/// profile ([`crate::profile_dir`]). Under Papote's data folder like it: never the system's
/// temporary folder (a profile holds what its pages stored), never the person's everyday
/// profile.
pub fn temp_profiles_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("browser").join("temp-profiles")
}

/// Whether another browser holds the profile folder `profile`, as far as can be told for sure
/// without starting one. Blocking: one file is opened.
///
/// On Windows, Chromium keeps `<profile>/lockfile` open for writing, shared for reading only
/// and deleted on close, for as long as the browser process using the folder lives. The file
/// being there says little (a power cut leaves it), but opening it for writing does: that is
/// refused with a sharing violation exactly while a process holds it. A file that opens was
/// left behind and holds nothing.
#[cfg(windows)]
pub(crate) fn held(profile: &Path) -> bool {
    /// `ERROR_SHARING_VIOLATION`.
    const SHARING_VIOLATION: i32 = 32;
    match OpenOptions::new()
        .write(true)
        .open(profile.join("lockfile"))
    {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(SHARING_VIOLATION),
    }
}

/// Whether another browser holds the profile folder `profile`, as far as can be told for sure
/// without starting one: never, here.
///
/// On Linux and macOS, Chromium's `SingletonLock` in the folder is a symbolic link naming the
/// holder's host and process id. A crash leaves it behind, and telling a live holder from a
/// dead one is what the browser itself does at its start (it takes a dead one's place). So
/// the link is not read: the launch's result decides ([`falls_back`]).
#[cfg(not(windows))]
pub(crate) fn held(_profile: &Path) -> bool {
    false
}

/// The exit code of a browser that handed its command line to the one holding its profile
/// folder, and left: a success. What Edge answered on the shared profile on 2026-12-09, every
/// time: the failure this fallback is for.
const HANDED_OVER: i32 = 0;
/// The exit code of a browser that found its profile folder held and could not hand its
/// command line over: Chromium's result code for a profile in use. What Edge 158 answers in
/// `tests/temp_profile.rs`, where the holder is headless.
const PROFILE_IN_USE: i32 = 21;

/// Whether a failed start on the shared profile is retried on a temporary one: only when the
/// browser exited before opening its channel with [`HANDED_OVER`] or [`PROFILE_IN_USE`], the
/// two ways a browser leaves a folder another one holds. Nothing else is: a browser not found,
/// a crash (any other code, or none), a start that timed out or a program that could not be
/// run would fail the same way on any folder, and must be seen.
pub(crate) fn falls_back(error: &BrowserError) -> bool {
    let BrowserError::ExitedEarly { code, .. } = error else {
        return false;
    };
    matches!(code, Some(HANDED_OVER | PROFILE_IN_USE))
}

/// Starts on the shared profile `shared`, or on a new temporary one under `temp_root` when the
/// shared one is held: `shared_held` ([`held`]) said so, or the start on it failed as
/// [`falls_back`] tells. `launch` starts on the folder it is given; it is called once, or
/// twice for a start retried. Answers what `launch` gave and the temporary profile it runs on,
/// to keep as long as it runs. A failed start on a temporary profile removes the folder and is
/// answered as it is: there is no second retry.
pub(crate) async fn launch_on<T, L, Fut>(
    shared: &Path,
    temp_root: &Path,
    shared_held: bool,
    mut launch: L,
) -> Result<(T, Option<TempProfile>), BrowserError>
where
    L: FnMut(PathBuf) -> Fut,
    Fut: Future<Output = Result<T, BrowserError>>,
{
    if !shared_held {
        match launch(shared.to_owned()).await {
            Ok(started) => return Ok((started, None)),
            Err(error) if falls_back(&error) => {}
            Err(error) => return Err(error),
        }
    }
    let temp = TempProfile::create(temp_root).await?;
    match launch(temp.dir().to_owned()).await {
        Ok(started) => Ok((started, Some(temp))),
        Err(error) => {
            temp.remove().await;
            Err(error)
        }
    }
}

/// A temporary profile folder, kept by the engine that runs on it. Removed with
/// [`TempProfile::remove`], or in the background when dropped; what could not be removed (a
/// server killed, files still in use) is left unlocked for the next [`sweep`].
#[derive(Debug)]
pub(crate) struct TempProfile {
    dir: PathBuf,
    /// The lock that says the folder is in use; `None` once the removal has started.
    lock: Option<Lock>,
}

/// A temporary profile's lock file, locked.
#[derive(Debug)]
struct Lock {
    file: File,
    path: PathBuf,
}

impl TempProfile {
    /// Makes a new, empty profile folder under `root` (created when missing), locked.
    pub(crate) async fn create(root: &Path) -> Result<Self, BrowserError> {
        let folder = root.to_owned();
        match tokio::task::spawn_blocking(move || create(&folder)).await {
            Ok(made) => made,
            Err(e) => Err(failed(root, std::io::Error::other(e))),
        }
    }

    /// The folder.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Removes the folder and its lock file, trying for a few seconds while the browser's
    /// processes let go of its files. Call it once the browser has been stopped.
    pub(crate) async fn remove(mut self) {
        if let Some(lock) = self.lock.take() {
            remove(std::mem::take(&mut self.dir), lock).await;
        }
    }
}

impl Drop for TempProfile {
    fn drop(&mut self) {
        let Some(lock) = self.lock.take() else {
            return;
        };
        let dir = std::mem::take(&mut self.dir);
        match tokio::runtime::Handle::try_current() {
            // The engine dropped with it is being killed: its files are free in a moment.
            Ok(runtime) => {
                runtime.spawn(remove(dir, lock));
            }
            Err(_) => {
                remove_now(&dir, &lock.path);
            }
        }
    }
}

/// The name of a new temporary profile: this process's id and a count, so two servers on one
/// data folder do not reach for the same name. A name already there is skipped ([`create`]).
fn unique_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let count = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{count}", std::process::id())
}

fn failed(path: &Path, source: std::io::Error) -> BrowserError {
    BrowserError::Profile {
        path: path.to_owned(),
        source,
    }
}

/// Makes a temporary profile under `root`: its lock file first, new and locked, then its
/// folder, so a folder is never there without a lock some server holds.
fn create(root: &Path) -> Result<TempProfile, BrowserError> {
    std::fs::create_dir_all(root).map_err(|e| failed(root, e))?;
    for _ in 0..NAME_TRIES {
        let dir = root.join(unique_name());
        let path = dir.with_extension(LOCK_EXTENSION);
        let file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(failed(&path, e)),
        };
        match file.try_lock() {
            Ok(()) => {}
            // Another server's sweep opened the new file first; it removes it.
            Err(std::fs::TryLockError::WouldBlock) => continue,
            Err(std::fs::TryLockError::Error(e)) => {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Err(failed(&path, e));
            }
        }
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                let lock = Some(Lock { file, path });
                return Ok(TempProfile { dir, lock });
            }
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(&path);
                if e.kind() != ErrorKind::AlreadyExists {
                    return Err(failed(&dir, e));
                }
            }
        }
    }
    let none = std::io::Error::other("no free name for a temporary profile");
    Err(failed(root, none))
}

/// Removes the folder `dir` and then its lock file; `false` when the folder could not be
/// removed (its files are in use), the lock file then staying for a later try.
fn remove_now(dir: &Path, lock: &Path) -> bool {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(_) => return false,
    }
    let _ = std::fs::remove_file(lock);
    true
}

/// Removes `dir` and its lock file, trying again while its files are in use. The lock is kept
/// until the end, so no sweep takes the folder meanwhile.
async fn remove(dir: PathBuf, lock: Lock) {
    for attempt in 0..REMOVE_TRIES {
        if attempt > 0 {
            tokio::time::sleep(REMOVE_PAUSE).await;
        }
        let (dir, path) = (dir.clone(), lock.path.clone());
        let removed = tokio::task::spawn_blocking(move || remove_now(&dir, &path)).await;
        if removed.unwrap_or(false) {
            break;
        }
    }
    drop(lock.file);
}

/// Removes the temporary profiles under `root` that no engine runs on: those left by a server
/// that was killed, or whose removal failed. A profile in use, by this server or another one
/// on the same data folder, has its lock held and is left alone. A folder with no lock file is
/// not touched: it is not known to be free (another server's sweep running between the two
/// steps of [`create`] can take a new profile's lock file away), and its own engine removes it.
pub(crate) async fn sweep(root: &Path) {
    let root = root.to_owned();
    let _ = tokio::task::spawn_blocking(move || sweep_now(&root)).await;
}

fn sweep_now(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(OsStr::to_str) != Some(LOCK_EXTENSION) {
            continue;
        }
        let Ok(file) = OpenOptions::new().write(true).open(&path) else {
            continue;
        };
        if file.try_lock().is_ok() {
            remove_now(&path.with_extension(""), &path);
        }
    }
}
