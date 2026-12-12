//! Profiles: what a new session starts (wiki: Terminal plugin, Profiles).
//!
//! The core detects the shells installed on the machine, because the plugin has no file or
//! program grant to do it itself; the plugin adds the person's custom profiles and applies the
//! default. Detection reads the machine only through [`System`], so every table row is tested
//! with a fake file system and fake probes, and the one real implementation, [`RealSystem`],
//! runs its probes through `papote-process`.

mod default;
mod env;
mod path_search;
mod program;
mod system;
mod unix;
mod vswhere;
mod windows;
mod wsl;

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

pub use default::{DefaultProfile, default_profile};
pub use env::session_env;
pub use program::find_program;
pub use system::{RealSystem, System};

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// The longest any one probing command (`wsl.exe -l -q`, `vswhere.exe`) may run. The probes
/// run at once, so a whole pass stays under the wiki's 5 s.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// A profile's stable id, made from its kind and path (`pwsh`, `wsl:Ubuntu`, `gitbash`), so a
/// saved `defaultProfile` keeps meaning across launches and detection passes. It is not a
/// ULID: the same shell on the same machine always gets the same id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(String);

impl ProfileId {
    /// Wraps an id read back from a setting or a request; any string is accepted, an unknown
    /// one simply matches no profile.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id as written in settings and on the wire.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// Where a profile comes from: the core's detection, or the person's own, which the plugin
/// stores in its `${data}` folder and never in the workspace's settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProfileSource {
    /// Found on the machine by [`detect`].
    Detected,
    /// Made by the person in the plugin's settings.
    Custom,
}

/// What a new session starts: `{ id, name, icon, argv, env, source }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Stable across passes; see [`ProfileId`].
    pub id: ProfileId,
    /// What the new-session menu shows.
    pub name: String,
    /// A Lucide icon name.
    pub icon: String,
    /// The program, as an absolute path, then its arguments. Never empty.
    pub argv: Vec<String>,
    /// Added to the session's environment last, over [`session_env`]'s own names.
    pub env: BTreeMap<String, String>,
    /// Detected or custom.
    pub source: ProfileSource,
}

/// The OS whose table applies. Passed in rather than read from `cfg!` so that every table is
/// tested on every OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// The Windows table: PowerShell, pwsh, cmd, Git Bash, WSL, Visual Studio.
    Windows,
    /// `/etc/shells` and `$SHELL`, each started as a login shell (`-l`): an app launched from
    /// the desktop has no login `PATH` on macOS.
    MacOs,
    /// `/etc/shells` and `$SHELL`.
    Linux,
}

impl Platform {
    /// The platform this build runs on (BSDs use the Linux table).
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// The result of a detection pass.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Detected {
    /// In the order of the wiki's table, each shell once (by canonical path).
    pub profiles: Vec<Profile>,
    /// The profile that is the server's `$SHELL` (macOS and Linux only): the default when the
    /// person chose none.
    pub login_shell: Option<ProfileId>,
}

/// A profile found by a table row, with the path that identifies the shell for de-duplication.
pub(crate) struct Candidate {
    pub profile: Profile,
    /// The file that makes it this shell: the program for most; for a Visual Studio profile,
    /// the script or module it loads (its program is the plain `cmd` or `powershell`); for a
    /// WSL distribution, a path made of `wsl.exe` and the distribution's name.
    pub identity: PathBuf,
}

impl Candidate {
    /// A detected profile with no environment of its own.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        icon: &str,
        argv: Vec<String>,
        identity: PathBuf,
    ) -> Self {
        Self {
            profile: Profile {
                id: ProfileId::new(id),
                name: name.into(),
                icon: icon.to_owned(),
                argv,
                env: BTreeMap::new(),
                source: ProfileSource::Detected,
            },
            identity,
        }
    }
}

/// Detects the shells of the machine, per the wiki's table for `platform`. Never fails: a row
/// whose file is missing or whose probe errs or times out contributes nothing.
pub async fn detect(sys: &dyn System, platform: Platform) -> Detected {
    match platform {
        Platform::Windows => Detected {
            profiles: dedupe(sys, windows::detect(sys).await).await,
            login_shell: None,
        },
        Platform::MacOs | Platform::Linux => {
            let (candidates, login_shell) = unix::detect(sys, platform).await;
            Detected {
                profiles: dedupe(sys, candidates).await,
                login_shell,
            }
        }
    }
}

/// Keeps the first candidate of each canonical identity, and the first of each id.
async fn dedupe(sys: &dyn System, candidates: Vec<Candidate>) -> Vec<Profile> {
    let mut seen_paths = HashSet::new();
    let mut seen_ids = HashSet::new();
    let mut out = Vec::new();
    for c in candidates {
        let key = sys
            .canonical(&c.identity)
            .await
            .unwrap_or_else(|| c.identity.clone());
        if seen_ids.contains(&c.profile.id) || !seen_paths.insert(key) {
            continue;
        }
        seen_ids.insert(c.profile.id.clone());
        out.push(c.profile);
    }
    out
}

/// A path as a `String` for `argv`; `None` for a path that is not Unicode, whose profile is
/// skipped (it could not travel in JSON).
pub(crate) fn path_str(path: &std::path::Path) -> Option<String> {
    path.to_str().map(str::to_owned)
}
