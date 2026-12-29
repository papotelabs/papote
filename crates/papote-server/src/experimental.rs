//! The experimental flags as the server keeps them: `experimental.json` in its data folder
//! ([`papote_core::experimental`]), and the value in memory that the gated methods read and the
//! background tasks watch ([`Experimental::watch`]): a source check schedule waits on it, so
//! turning a flag off stops it and turning it on starts it again.
//!
//! The file is written beside, then renamed over, so the app, which reads it too (Papote's own
//! updates), never meets half a file.

use crate::network::Network;
use papote_core::experimental::{self, ExperimentalFlag, ExperimentalFlags, FILE_NAME};
use std::path::{Path, PathBuf};
use tokio::sync::watch;

/// The flags of this server. One per server, shared by the app's methods and its plugin
/// sources.
#[derive(Debug)]
pub struct Experimental {
    /// The file; `None` keeps the flags in memory only (tests, a server without a data folder).
    path: Option<PathBuf>,
    /// Why the file could not be read at load; every change is then refused, so the defaults
    /// never overwrite the person's flags.
    unreadable: Option<String>,
    /// Held from writing the file to publishing the value and running what the change starts
    /// or stops ([`Experimental::set_then`]): the last written is the one held, and acted on.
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
            unreadable: None,
            saving: tokio::sync::Mutex::new(()),
            flags: watch::channel(flags).0,
        }
    }

    /// Reads `experimental.json` in `data_dir`. Blocking. The flags are the defaults when the
    /// file is missing; the defaults too, with the warning returned to log, when it cannot be
    /// parsed (it is moved aside first). When it cannot be read, the defaults are kept in
    /// memory, the warning is returned, and every change is refused so the file is never
    /// overwritten.
    pub fn load(data_dir: &Path) -> (Self, Option<String>) {
        let path = path_in(data_dir);
        let (flags, warning, unreadable) = match load_file(&path) {
            Ok((flags, warning)) => (flags, warning, None),
            Err(why) => (ExperimentalFlags::default(), Some(why.clone()), Some(why)),
        };
        let this = Self {
            path: Some(path),
            unreadable,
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
        self.set_then(flag, enabled, |before, after| (before, after))
            .await
    }

    /// As [`Experimental::set`], then `effects` with the flags before and after, still under
    /// the same hold: what a change starts or stops (the MCP registry opened or closed) runs
    /// in the order the changes were saved, so a change that overlaps another never leaves
    /// its effects behind the other's. `effects` must not wait: it runs while every other
    /// change waits.
    pub async fn set_then<T>(
        &self,
        flag: ExperimentalFlag,
        enabled: bool,
        effects: impl FnOnce(ExperimentalFlags, ExperimentalFlags) -> T,
    ) -> Result<T, String> {
        let _saving = self.saving.lock().await;
        let before = self.now();
        let after = before.with(flag, enabled);
        if let Some(why) = &self.unreadable {
            return Err(format!("{FILE_NAME} was not changed: {why}"));
        }
        if let Some(path) = self.path.clone() {
            tokio::task::spawn_blocking(move || save(&path, after))
                .await
                .map_err(|e| format!("{FILE_NAME} could not be written: {e}"))??;
        }
        self.flags.send_replace(after);
        Ok(effects(before, after))
    }
}

impl experimental::FlagSource for Experimental {
    fn flags(&self) -> ExperimentalFlags {
        self.now()
    }
}

/// What a start in remote mode without the `remoteBackend` flag is refused with.
pub const REMOTE_BACKEND_REFUSAL: &str = "the remote backend is experimental: turn it on in Settings › Experimental, or pass --experimental remote-backend";

/// The `--experimental` name of [`ExperimentalFlag::RemoteBackend`].
pub const REMOTE_BACKEND_ARG: &str = "remote-backend";

/// Whether a server with `network` may start: always for the local sidecar; in remote mode
/// ([`Network::uses_remote_options`]) only with `opted_in` (`--experimental remote-backend`) or
/// `remoteBackend` on in `flags` (`experimental.json`, read once at start).
///
/// The flag is read at start only: turning it off in Settings while a server runs in remote
/// mode does not stop it; it applies at the next start.
pub fn check_remote_backend(
    network: &Network,
    opted_in: bool,
    flags: ExperimentalFlags,
) -> Result<(), String> {
    if network.uses_remote_options() && !opted_in && !flags.remote_backend {
        return Err(REMOTE_BACKEND_REFUSAL.to_owned());
    }
    Ok(())
}

/// The file's path in `data_dir`.
pub fn path_in(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// The flags in `path`: the defaults when it is missing; the defaults and a warning when it
/// cannot be parsed (it is moved aside); an error when it cannot be read.
pub fn load_file(path: &Path) -> Result<(ExperimentalFlags, Option<String>), String> {
    crate::atomic_file::read_or_default(path, experimental::parse)
}

/// The flags in `path` as they read now, changing nothing: the defaults when the file is
/// missing, cannot be read or cannot be parsed. For the look the server takes before it holds
/// its data folder's lock; a damaged file is moved aside, and said, by [`Experimental::load`]
/// once the lock is held. Blocking.
pub fn peek_file(path: &Path) -> ExperimentalFlags {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| experimental::parse(&text).ok())
        .unwrap_or_default()
}

/// Writes `flags` as the whole of `path` ([`crate::general::save`]).
fn save(path: &Path, flags: ExperimentalFlags) -> Result<(), String> {
    crate::general::save(path, &experimental::to_text(flags))
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_missing_file_is_the_defaults_without_a_warning() {
        let tmp = tempfile::tempdir().unwrap();
        let (flags, warning) = load_file(&tmp.path().join(FILE_NAME)).unwrap();
        assert_eq!(flags, ExperimentalFlags::default());
        assert!(flags.updates && !flags.remote_marketplace && !flags.experimental_plugins);
        assert_eq!(warning, None);
    }

    #[test]
    fn a_damaged_file_is_the_defaults_with_a_warning() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(path_in(dir), "{ remoteMarketplace: tru").unwrap();
        let (experimental, warning) = Experimental::load(dir);
        assert_eq!(experimental.now(), ExperimentalFlags::default());
        assert!(warning.unwrap().contains(FILE_NAME));
        std::fs::write(path_in(dir), "{\"updates\": \"yes\"}").unwrap();
        let (experimental, warning) = Experimental::load(dir);
        assert!(experimental.now().updates && warning.is_some());
    }

    #[test]
    fn a_look_at_a_damaged_file_leaves_it_for_the_load_which_warns() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        assert_eq!(peek_file(&path_in(dir)), ExperimentalFlags::default());
        std::fs::write(path_in(dir), "{\"remoteBackend\": true}").unwrap();
        assert!(peek_file(&path_in(dir)).remote_backend);
        // Damaged: the look gives the defaults and moves nothing aside, however often.
        std::fs::write(path_in(dir), "{ remoteBackend: tru").unwrap();
        for _ in 0..2 {
            assert_eq!(peek_file(&path_in(dir)), ExperimentalFlags::default());
        }
        let names = |dir: &Path| -> Vec<String> {
            let all = std::fs::read_dir(dir).unwrap().flatten();
            all.map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names(dir), [FILE_NAME]);
        // The load that follows is the one that sets it aside, and it says so.
        let (_, warning) = Experimental::load(dir);
        let warning = warning.unwrap();
        assert!(warning.contains(FILE_NAME) && warning.contains("kept as"));
        assert!(names(dir).iter().all(|n| n.contains(".bad-")));
        // A folder in its place cannot be read: the defaults, and it stays.
        std::fs::create_dir(path_in(dir)).unwrap();
        assert_eq!(peek_file(&path_in(dir)), ExperimentalFlags::default());
        assert!(path_in(dir).is_dir());
    }

    #[test]
    fn a_file_without_updates_reads_it_on_and_an_explicit_false_stays_off() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(path_in(dir), "{\"experimentalPlugins\": true}").unwrap();
        let (flags, warning) = load_file(&path_in(dir)).unwrap();
        assert!(flags.updates && flags.experimental_plugins && !flags.remote_marketplace);
        assert_eq!(warning, None);
        std::fs::write(path_in(dir), "{\"updates\": false}").unwrap();
        let (flags, _) = load_file(&path_in(dir)).unwrap();
        assert!(!flags.updates);
    }

    #[test]
    fn remote_mode_needs_the_flag_or_the_command_line_and_the_sidecar_needs_neither() {
        let off = ExperimentalFlags::default();
        let on = off.with(ExperimentalFlag::RemoteBackend, true);
        let local = Network::local(0);
        assert_eq!(check_remote_backend(&local, false, off), Ok(()));
        let remote = |edit: fn(&mut Network)| {
            let mut n = Network::local(7420);
            edit(&mut n);
            n
        };
        let each: [fn(&mut Network); 6] = [
            |n| n.listen = "0.0.0.0:7420".parse().unwrap(),
            |n| n.behind_tls_proxy = true,
            |n| {
                n.public_origin =
                    Some(crate::network::PublicOrigin::parse("http://127.0.0.1:1").unwrap())
            },
            |n| n.trusted_proxies = vec!["10.0.0.1".parse().unwrap()],
            |n| n.shell_dir = Some(PathBuf::from("dist")),
            |n| {
                n.tls = Some(crate::network::TlsFiles {
                    cert: "c.pem".into(),
                    key: "k.pem".into(),
                })
            },
        ];
        for edit in each {
            let n = remote(edit);
            assert!(n.uses_remote_options(), "{n:?}");
            let refused = check_remote_backend(&n, false, off).unwrap_err();
            assert!(
                refused.contains("--experimental remote-backend"),
                "{refused}"
            );
            assert!(refused.contains("Settings › Experimental"), "{refused}");
            assert_eq!(check_remote_backend(&n, true, off), Ok(()), "command line");
            assert_eq!(check_remote_backend(&n, false, on), Ok(()), "the file");
        }
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_read_is_never_overwritten_by_a_change() {
        let tmp = tempfile::tempdir().unwrap();
        // A folder named as the file: reading it fails, but not with "not found".
        std::fs::create_dir(path_in(tmp.path())).unwrap();
        let (experimental, warning) = Experimental::load(tmp.path());
        assert!(warning.unwrap().contains("could not be read"));
        let err = experimental
            .set(ExperimentalFlag::RemoteMarketplace, true)
            .await
            .unwrap_err();
        assert!(err.contains("was not changed"));
        assert!(!experimental.now().remote_marketplace);
        assert!(path_in(tmp.path()).is_dir());
    }

    #[tokio::test]
    async fn a_flag_set_is_saved_published_and_read_back() {
        let tmp = tempfile::tempdir().unwrap();
        // A data folder not made yet: saving makes it.
        let dir = tmp.path().join("data");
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
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn overlapping_changes_run_their_effects_in_the_order_they_were_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let (experimental, _) = Experimental::load(tmp.path());
        let experimental = std::sync::Arc::new(experimental);
        // What each change's effects saw, in the order they ran.
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let changes = (0..40).map(|at| {
            let (experimental, seen) = (experimental.clone(), seen.clone());
            tokio::spawn(async move {
                let flag = ExperimentalFlag::McpServers;
                experimental
                    .set_then(flag, at % 2 == 0, |before, after| {
                        seen.lock()
                            .unwrap()
                            .push((before.mcp_servers, after.mcp_servers));
                    })
                    .await
                    .unwrap();
            })
        });
        for change in changes.collect::<Vec<_>>() {
            change.await.unwrap();
        }
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 40);
        // Each change's effects start from where the one before them left the flag, and the
        // last effects run are those of the flag kept.
        for pair in seen.windows(2) {
            assert_eq!(pair[1].0, pair[0].1, "{seen:?}");
        }
        assert_eq!(seen.last().unwrap().1, experimental.now().mcp_servers);
    }
}
