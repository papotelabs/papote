//! The experimental flags as the server keeps them: `experimental.json` in its data folder
//! ([`papote_core::experimental`]), and the value in memory that the gated methods read and the
//! background tasks watch ([`Experimental::watch`]): a source check schedule waits on it, so
//! turning a flag off stops it and turning it on starts it again.
//!
//! The file is written beside, then renamed over, so the app, which reads it too (Papote's own
//! updates), never meets half a file.

use papote_core::experimental::{self, ExperimentalFlag, ExperimentalFlags, FILE_NAME};
use std::path::{Path, PathBuf};
use tokio::sync::watch;

/// The flags of this server. One per server, shared by the app's methods and its plugin
/// sources.
#[derive(Debug)]
pub struct Experimental {
    /// The file; `None` keeps the flags in memory only (tests, a server without a data folder).
    path: Option<PathBuf>,
    /// Held from writing the file to publishing the value: the last written is the one held.
    saving: tokio::sync::Mutex<()>,
    flags: watch::Sender<ExperimentalFlags>,
}

impl Default for Experimental {
    /// The default flags (`updates` on), in memory only.
    fn default() -> Self {
        Self::in_memory(ExperimentalFlags::default())
    }
}

impl Experimental {
    /// `flags`, never saved.
    pub fn in_memory(flags: ExperimentalFlags) -> Self {
        Self {
            path: None,
            saving: tokio::sync::Mutex::new(()),
            flags: watch::channel(flags).0,
        }
    }

    /// Reads `experimental.json` in `data_dir`. Blocking. The flags are the defaults when the
    /// file is missing; the defaults too, with the warning returned to log, when it cannot be
    /// read.
    pub fn load(data_dir: &Path) -> (Self, Option<String>) {
        let path = path_in(data_dir);
        let (flags, warning) = load_file(&path);
        let this = Self {
            path: Some(path),
            ..Self::in_memory(flags)
        };
        (this, warning)
    }

    /// The flags now.
    pub fn now(&self) -> ExperimentalFlags {
        *self.flags.borrow()
    }

    /// A receiver that sees every change from now on.
    pub fn watch(&self) -> watch::Receiver<ExperimentalFlags> {
        self.flags.subscribe()
    }

    /// Sets `flag` to `enabled`: written to the file first, then held and published. Answers
    /// the flags before and after; nothing changes when the file cannot be written.
    pub async fn set(
        &self,
        flag: ExperimentalFlag,
        enabled: bool,
    ) -> Result<(ExperimentalFlags, ExperimentalFlags), String> {
        let _saving = self.saving.lock().await;
        let before = self.now();
        let after = before.with(flag, enabled);
        if let Some(path) = self.path.clone() {
            tokio::task::spawn_blocking(move || save(&path, after))
                .await
                .map_err(|e| format!("{FILE_NAME} could not be written: {e}"))??;
        }
        self.flags.send_replace(after);
        Ok((before, after))
    }
}

impl experimental::FlagSource for Experimental {
    fn flags(&self) -> ExperimentalFlags {
        self.now()
    }
}

/// The file's path in `data_dir`.
pub fn path_in(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// The flags in `path`: the defaults when it is missing; the defaults and a warning when it
/// cannot be read or parsed.
pub fn load_file(path: &Path) -> (ExperimentalFlags, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match experimental::parse(&text) {
            Ok(flags) => (flags, None),
            Err(why) => (ExperimentalFlags::default(), Some(why)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (ExperimentalFlags::default(), None),
        Err(e) => (
            ExperimentalFlags::default(),
            Some(format!("{} could not be read: {e}", path.display())),
        ),
    }
}

/// Writes `flags` beside `path`, then renames it over.
fn save(path: &Path, flags: ExperimentalFlags) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be created: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, experimental::to_text(flags))
        .map_err(|e| format!("{} could not be written: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{} could not be written: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("papote-experimental-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_missing_file_is_the_defaults_without_a_warning() {
        let (flags, warning) = load_file(&temp_dir("missing").join(FILE_NAME));
        assert_eq!(flags, ExperimentalFlags::default());
        assert!(flags.updates && !flags.remote_marketplace && !flags.experimental_plugins);
        assert_eq!(warning, None);
    }

    #[test]
    fn a_damaged_file_is_the_defaults_with_a_warning() {
        let dir = temp_dir("damaged");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(path_in(&dir), "{ remoteMarketplace: tru").unwrap();
        let (experimental, warning) = Experimental::load(&dir);
        assert_eq!(experimental.now(), ExperimentalFlags::default());
        assert!(warning.unwrap().contains(FILE_NAME));
        std::fs::write(path_in(&dir), "{\"updates\": \"yes\"}").unwrap();
        let (experimental, warning) = Experimental::load(&dir);
        assert!(experimental.now().updates && warning.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_without_updates_reads_it_on_and_an_explicit_false_stays_off() {
        let dir = temp_dir("field");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(path_in(&dir), "{\"experimentalPlugins\": true}").unwrap();
        let (flags, warning) = load_file(&path_in(&dir));
        assert!(flags.updates && flags.experimental_plugins && !flags.remote_marketplace);
        assert_eq!(warning, None);
        std::fs::write(path_in(&dir), "{\"updates\": false}").unwrap();
        let (flags, _) = load_file(&path_in(&dir));
        assert!(!flags.updates);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_flag_set_is_saved_published_and_read_back() {
        let dir = temp_dir("saved");
        let (experimental, _) = Experimental::load(&dir);
        let mut watch = experimental.watch();
        let (before, after) = experimental
            .set(ExperimentalFlag::RemoteMarketplace, true)
            .await
            .unwrap();
        assert_eq!(before, ExperimentalFlags::default());
        assert!(after.remote_marketplace && after.updates);
        assert!(watch.has_changed().unwrap());
        assert_eq!(*watch.borrow_and_update(), after);
        let (again, warning) = Experimental::load(&dir);
        assert_eq!((again.now(), warning), (after, None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
