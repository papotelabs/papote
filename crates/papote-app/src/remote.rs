//! The remote backend setting: use a `papote-server` running elsewhere instead of the sidecar.
//!
//! Where it comes from, strongest first:
//!
//! 1. The environment: `PAPOTE_REMOTE_URL` (`https://host[:port]`) and `PAPOTE_REMOTE_KEY_FILE`
//!    (a file holding the access key). Nothing is saved; for scripts and tests.
//! 2. The saved setting: the address in `remote.json` in the app's data folder, the access key
//!    in the OS keychain ([`KeyStore`]), saved with the origin it is for. Never the key in a file,
//!    a log, an argument or an error.
//!
//! All of it is behind the experimental `remoteBackend` flag (`experimental.json`): while it is
//! off nothing is read, not the keychain, not the key file, and the app runs its own sidecar
//! ([`Remote::plan`]).
//!
//! What the app connects to ([`Resolved`]) is the address only, found without the keychain, so
//! the window's policy and the first window do not wait for it. The key is read when it is needed,
//! to trade it for a session ([`Remote::key_for`]), and only for the address it was saved with.
//!
//! With no setting, the app runs its own sidecar. A setting that is there but unusable (a key file
//! that cannot be read, a key missing from the keychain) is [`Resolved::Broken`]: the app starts
//! no sidecar and `launch` says why, rather than quietly running a local backend the person did
//! not ask for.

use crate::remote_address::{AccessKey, Address, parse_address};
use crate::remote_key_file::read_key_file;
use crate::remote_keys::{KeyStore, Stored};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// The environment variable naming the remote backend's address.
pub const ENV_URL: &str = "PAPOTE_REMOTE_URL";
/// The environment variable naming the file that holds the remote backend's access key.
pub const ENV_KEY_FILE: &str = "PAPOTE_REMOTE_KEY_FILE";

/// The address file's name, in the app's data folder.
const FILE_NAME: &str = "remote.json";

/// What is said while the experimental flag is off.
pub const FLAG_OFF: &str = "The remote backend is experimental and its remoteBackend flag is off (Settings › Experimental).";

/// What is said of a key saved for another address than the one in use.
const OTHER_ADDRESS: &str = "The access key saved in the OS keychain belongs to another address than the remote backend's: type the access key again, or clear the remote backend.";

/// How long a failed read of the keychain waits before it is tried again: it may be locked, or
/// the Secret Service not up yet.
const READ_BACKOFF: [Duration; 4] = [
    Duration::from_millis(250),
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
];

/// What waits between two reads of the keychain (a thread's sleep; tests give their own).
pub type Sleeper = Arc<dyn Fn(Duration) + Send + Sync>;

/// One save or clear at a time in the process, whatever the [`Remote`] that makes it.
static WRITING: Mutex<()> = Mutex::new(());
/// Makes each temporary file's name its own.
static STAGED: AtomicU64 = AtomicU64::new(0);

/// The two environment variables, as read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Env {
    /// `PAPOTE_REMOTE_URL`.
    pub url: Option<String>,
    /// `PAPOTE_REMOTE_KEY_FILE`.
    pub key_file: Option<PathBuf>,
}

impl Env {
    /// Reads the process's environment; an empty value is no value.
    pub fn from_process() -> Self {
        let read = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        Self {
            url: read(ENV_URL).map(|v| v.to_string_lossy().into_owned()),
            key_file: read(ENV_KEY_FILE).map(PathBuf::from),
        }
    }
}

/// Where the active setting came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The environment variables.
    Env,
    /// The saved setting.
    Saved,
}

/// What the app should connect to. Holds no key: see [`Remote::key_for`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// No remote backend: the app's own sidecar.
    Local,
    /// A remote backend.
    Remote {
        /// Its address.
        address: Address,
        /// Where the setting is from.
        source: Source,
    },
    /// A remote backend is set but unusable; the sentence says why. No sidecar is started.
    Broken(String),
}

/// The address file's content.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    address: Option<String>,
}

/// The remote backend setting of one data folder, with its keychain.
#[derive(Clone)]
pub struct Remote {
    file: PathBuf,
    /// The server's `experimental.json` in the same folder, for the `remoteBackend` flag.
    flags_file: PathBuf,
    pub(crate) keys: Arc<dyn KeyStore>,
    env: Env,
    sleep: Sleeper,
}

impl Remote {
    /// The setting kept in `data_dir`, its key in `keys`, with `env` over it.
    pub fn new(data_dir: &Path, keys: Arc<dyn KeyStore>, env: Env) -> Self {
        Self {
            file: data_dir.join(FILE_NAME),
            flags_file: data_dir.join(papote_core::experimental::FILE_NAME),
            keys,
            env,
            sleep: Arc::new(std::thread::sleep),
        }
    }

    /// The same setting, with `sleep` between two reads of the keychain (for tests).
    #[cfg(test)]
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    /// Whether the experimental `remoteBackend` flag is on in `experimental.json`, read now
    /// (a missing or damaged file reads as off; the damage is the updates flag's to report).
    /// Blocking.
    pub fn enabled(&self) -> bool {
        crate::experimental_flag::load(&self.flags_file)
            .0
            .remote_backend
    }

    /// What the app connects to if it started now: [`Remote::setting`] while the flag is on, else
    /// [`Resolved::Local`], whatever is saved or in the environment, and nothing else read.
    /// Blocking (files).
    pub fn plan(&self) -> Resolved {
        if self.enabled() {
            self.setting()
        } else {
            Resolved::Local
        }
    }

    /// Whether a saved or environment setting exists that the flag being off keeps unused. Looks
    /// for the files and the variable only. Blocking.
    pub fn set_aside(&self) -> bool {
        !self.enabled() && (self.env.url.is_some() || self.file.exists())
    }

    /// The address to connect to: the environment, else the saved setting, else local, whatever
    /// the flag says. Never reads the keychain or the key file. Blocking (a file).
    pub fn setting(&self) -> Resolved {
        if let Some(url) = &self.env.url {
            return self.setting_env(url);
        }
        match self.saved_address() {
            Ok(None) => Resolved::Local,
            Ok(Some(address)) => Resolved::Remote {
                address,
                source: Source::Saved,
            },
            Err(why) => Resolved::Broken(why),
        }
    }

    fn setting_env(&self, url: &str) -> Resolved {
        let broken = |why: String| Resolved::Broken(format!("{ENV_URL}: {why}"));
        match parse_address(url) {
            Err(why) => broken(why),
            Ok(_) if self.env.key_file.is_none() => broken(format!("{ENV_KEY_FILE} is not set.")),
            Ok(address) => Resolved::Remote {
                address,
                source: Source::Env,
            },
        }
    }

    /// The access key for the backend at `address` from `source`: the key file, or the keychain's
    /// entry when it was saved for this very origin (never a key saved for another). A failed read
    /// of the keychain is tried again after a short wait, a few times, and is never "no key".
    /// Refused while the flag is off. Blocking.
    pub fn key_for(&self, address: &Address, source: Source) -> Result<AccessKey, String> {
        if !self.enabled() {
            return Err(FLAG_OFF.into());
        }
        match source {
            Source::Env => {
                let file = (self.env.key_file.as_deref())
                    .ok_or_else(|| format!("{ENV_URL}: {ENV_KEY_FILE} is not set."))?;
                read_key_file(file).map_err(|why| format!("{ENV_URL}: {why}"))
            }
            Source::Saved => match self.read_entry()? {
                None => Err("The remote backend's access key is missing from the OS keychain: set the remote backend again, or clear it.".into()),
                Some(stored) if stored.origin == address.https() => Ok(stored.key),
                Some(_) => Err(OTHER_ADDRESS.into()),
            },
        }
    }

    /// The keychain's entry, read again after a wait when the read fails.
    fn read_entry(&self) -> Result<Option<Stored>, String> {
        let mut read = self.keys.get();
        for wait in READ_BACKOFF {
            if read.is_ok() {
                break;
            }
            (self.sleep)(wait);
            read = self.keys.get();
        }
        read
    }

    /// The saved address: `None` when there is none.
    pub fn saved_address(&self) -> Result<Option<Address>, String> {
        let text = match std::fs::read_to_string(&self.file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{} could not be read: {e}", self.file.display())),
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let saved: Saved = serde_json::from_str(text)
            .map_err(|e| format!("{FILE_NAME} could not be read: {e}"))?;
        match saved.address {
            None => Ok(None),
            Some(address) => parse_address(&address)
                .map(Some)
                .map_err(|why| format!("{FILE_NAME}: {why}")),
        }
    }

    /// Whether a key is saved in the keychain for the saved address; an error when the one saved
    /// there is for another address.
    pub fn key_saved(&self) -> Result<bool, String> {
        let Some(stored) = self.keys.get()? else {
            return Ok(false);
        };
        match self.saved_address() {
            Ok(Some(address)) if address.https() == stored.origin => Ok(true),
            Ok(Some(_)) => Err(OTHER_ADDRESS.into()),
            // No address, or a damaged file the status says of itself.
            Ok(None) | Err(_) => Ok(false),
        }
    }

    /// Saves `address` and, when given, `key`; without one the saved key stays, which needs one to
    /// exist and to be for this origin (scheme, host and port: [`Address`] is normalised, so
    /// equality is origin equality). The saved key never goes to another host: a new address comes
    /// with a new key.
    ///
    /// The keychain's entry holds the origin with the key, and [`Remote::key_for`] gives a key to
    /// its own origin only, so a crash between the two writes, a failed rollback or another
    /// program's rewrite of the address file leaves a setting that reads as broken, never a key
    /// paired with another host. Still the address file is written aside first (under a name of its
    /// own), then the entry is set, then the file is moved over; a failure puts back the previous
    /// entry when it could be read, and touches nothing else.
    pub fn save(&self, address: &Address, key: Option<&AccessKey>) -> Result<(), String> {
        let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let origin = address.https();
        let text = serde_json::to_string_pretty(&Saved {
            address: Some(origin.clone()),
        })
        .map_err(|e| e.to_string())?;
        let Some(key) = key else {
            match self.keys.get()? {
                None => return Err("Enter the access key: none is saved yet.".into()),
                Some(stored) if stored.origin != origin => {
                    return Err("Type the access key again for a new address.".into());
                }
                Some(_) => {}
            }
            let tmp = stage(&self.file, &text)?;
            return commit(&tmp, &self.file);
        };
        // `None`: the old entry could not be read, so there is nothing known to put back.
        let previous = self.keys.get().ok();
        let tmp = stage(&self.file, &text)?;
        if let Err(why) = self.keys.set(&Stored {
            origin,
            key: key.clone(),
        }) {
            let _ = std::fs::remove_file(&tmp);
            return Err(why);
        }
        commit(&tmp, &self.file).inspect_err(|_| {
            // Best effort: the failure to report is the file's.
            let _ = match &previous {
                Some(Some(old)) => self.keys.set(old),
                Some(None) => self.keys.delete(),
                None => Ok(()),
            };
        })
    }

    /// Forgets the saved address and key: the address file first, so the app is back to its own
    /// sidecar even when the keychain refuses.
    pub fn clear(&self) -> Result<(), String> {
        let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_file(&self.file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{} could not be removed: {e}", self.file.display())),
        }
        self.keys.delete()
    }

    /// The setting with its key, as `launch` ends up with it: `None` for the sidecar, the reason
    /// when the setting or its key is unusable. For tests.
    #[cfg(test)]
    pub fn keyed(&self) -> Result<Option<(Address, AccessKey, Source)>, String> {
        match self.setting() {
            Resolved::Local => Ok(None),
            Resolved::Broken(why) => Err(why),
            Resolved::Remote { address, source } => {
                let key = self.key_for(&address, source)?;
                Ok(Some((address, key, source)))
            }
        }
    }
}

/// Writes `text` beside `path`, under a name of its own, and returns that temporary file, for
/// [`commit`].
fn stage(path: &Path, text: &str) -> Result<PathBuf, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be created: {e}", dir.display()))?;
    }
    let n = STAGED.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{n}.tmp", std::process::id()));
    std::fs::write(&tmp, text)
        .map_err(|e| format!("{} could not be written: {e}", tmp.display()))?;
    Ok(tmp)
}

/// Renames the staged `tmp` over `path`, so a crash leaves no half a file. A failure removes it.
fn commit(tmp: &Path, path: &Path) -> Result<(), String> {
    std::fs::rename(tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(tmp);
        format!("{} could not be written: {e}", path.display())
    })
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "remote_hostile_tests.rs"]
mod hostile_tests;

#[cfg(test)]
#[path = "remote_origin_tests.rs"]
mod origin_tests;

#[cfg(test)]
#[path = "remote_bind_tests.rs"]
mod bind_tests;
