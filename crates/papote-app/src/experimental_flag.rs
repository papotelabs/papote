//! Whether Papote's own updates are on: the `updates` experimental flag (Settings ›
//! Experimental, [`papote_core::experimental`]).
//!
//! The server owns the flags and saves them in `experimental.json` in its data folder, which is
//! the app's own (the app hands it over as `--data-dir`); the shell sets them over the server's
//! WebSocket, which the app does not speak. So the app reads the file: at start, before each
//! `update_*` command (a flag the shell just set is seen at once), and every [`POLL`] while it
//! runs, so a flag turned on starts the schedule and one turned off stops it without the shell
//! having to tell the app. The server writes the file whole (beside, then renamed over).
//!
//! A missing file reads as [`ExperimentalFlags::default`] (`updates` on: a fresh install checks
//! for updates); so does a file that cannot be parsed, with a warning logged once per new
//! reason. A file saying `"updates": false` keeps them off, and so does a file that cannot be
//! read (it may say so): the opt-out fails closed.

use papote_core::experimental::{self, ExperimentalFlags, FILE_NAME};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::watch;

/// How often the running app reads the file again.
pub const POLL: Duration = Duration::from_secs(5);

/// The `updates` flag as last read from the file, watched by the update schedule.
pub struct UpdatesFlag {
    path: PathBuf,
    on: watch::Sender<bool>,
    /// The last warning logged, so a damaged file is not reported every [`POLL`].
    warned: Mutex<Option<String>>,
}

impl UpdatesFlag {
    /// Reads `experimental.json` in `data_dir` now. Blocking (a small file).
    pub fn read(data_dir: &Path) -> Self {
        let this = Self {
            path: data_dir.join(FILE_NAME),
            on: watch::channel(false).0,
            warned: Mutex::new(None),
        };
        this.refresh();
        this
    }

    /// A receiver that sees each change found by a read.
    pub fn watch(&self) -> watch::Receiver<bool> {
        self.on.subscribe()
    }

    /// Reads the file again, publishes the flag when it changed, and answers it. Blocking.
    pub fn refresh(&self) -> bool {
        let (flags, warning) = load(&self.path);
        self.warn(warning);
        self.on.send_if_modified(|on| {
            let changed = *on != flags.updates;
            *on = flags.updates;
            changed
        });
        flags.updates
    }

    fn warn(&self, warning: Option<String>) {
        let mut warned = self.warned.lock().unwrap_or_else(PoisonError::into_inner);
        if *warned != warning {
            if let Some(why) = &warning {
                log::warn!("{why}");
                eprintln!("papote-app: {why}");
            }
            *warned = warning;
        }
    }
}

/// The flags in `path`: the defaults when it is missing; the defaults and a warning when it
/// cannot be parsed. A file that cannot be read (anything but "not found") fails closed: the
/// flags come with `updates` off and a warning, as the person may have opted out.
pub fn load(path: &Path) -> (ExperimentalFlags, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match experimental::parse(&text) {
            Ok(flags) => (flags, None),
            Err(why) => (ExperimentalFlags::default(), Some(why)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (ExperimentalFlags::default(), None),
        Err(e) => (
            ExperimentalFlags {
                updates: false,
                ..ExperimentalFlags::default()
            },
            Some(format!(
                "{} could not be read: {e}; updates are off until it can",
                path.display()
            )),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("papote-flag-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn updates_are_on_without_the_file_and_with_a_damaged_one() {
        let d = dir("default");
        let (flags, warning) = load(&d.join(FILE_NAME));
        assert_eq!((flags, warning), (ExperimentalFlags::default(), None));
        assert!(UpdatesFlag::read(&d).refresh());
        std::fs::write(d.join(FILE_NAME), "{\"updates\": tru").unwrap();
        let (flags, warning) = load(&d.join(FILE_NAME));
        assert_eq!(flags, ExperimentalFlags::default());
        assert!(warning.unwrap().contains(FILE_NAME));
        std::fs::write(d.join(FILE_NAME), "{\"updates\": \"yes\"}").unwrap();
        let (flags, warning) = load(&d.join(FILE_NAME));
        assert!(flags.updates && warning.is_some());
        assert!(UpdatesFlag::read(&d).refresh());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_cannot_be_read_turns_updates_off() {
        let d = dir("unreadable");
        // A folder where the file should be: not "not found", yet unreadable.
        std::fs::create_dir(d.join(FILE_NAME)).unwrap();
        let (flags, warning) = load(&d.join(FILE_NAME));
        assert!(!flags.updates);
        assert!(warning.unwrap().contains("could not be read"));
        assert!(!UpdatesFlag::read(&d).refresh());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_without_updates_reads_it_on_and_an_explicit_false_stays_off() {
        let d = dir("field");
        std::fs::write(d.join(FILE_NAME), "{\"remoteMarketplace\": true}").unwrap();
        let (flags, warning) = load(&d.join(FILE_NAME));
        assert!(flags.updates && flags.remote_marketplace && warning.is_none());
        std::fs::write(d.join(FILE_NAME), "{\"updates\": false}").unwrap();
        assert!(!UpdatesFlag::read(&d).refresh());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_read_after_the_server_saved_sees_the_flag_and_tells_the_watchers() {
        let d = dir("on");
        let off = ExperimentalFlags {
            updates: false,
            ..ExperimentalFlags::default()
        };
        std::fs::write(d.join(FILE_NAME), experimental::to_text(off)).unwrap();
        let flag = UpdatesFlag::read(&d);
        assert!(!flag.refresh());
        let mut watch = flag.watch();
        watch.borrow_and_update();
        std::fs::write(
            d.join(FILE_NAME),
            experimental::to_text(ExperimentalFlags::default()),
        )
        .unwrap();
        assert!(flag.refresh());
        assert!(watch.has_changed().unwrap() && *watch.borrow_and_update());
        // The same value read again is no news.
        flag.refresh();
        assert!(!watch.has_changed().unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }
}
