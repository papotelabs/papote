//! The `files.*` roots a plugin asks for that cannot be used where Papote runs, and why: shown
//! on the add card, the store page and an added plugin's settings before the plugin fails to
//! start with them (wiki: Plugin sandbox). Pure: the server passes in the paths it knows.

use super::manifest::{Backend, BackendKind};
use super::permissions::{HostOs, Permissions, root_usable_on};
use super::root_paths::{reaches_app_data, segments, variable_of};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;

/// One `files.*` root, as written in the manifest, that the plugin would fail to start with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct UnusableRoot {
    /// The root as the manifest writes it (`/opt/tool`, `${home}`).
    pub root: String,
    /// Why it cannot be used.
    pub reason: UnusableReason,
}

/// Why a root cannot be used here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UnusableReason {
    /// A literal path that can never be absolute on the OS Papote runs on (`/opt/tool` on
    /// Windows, `C:/tools` elsewhere): [`super::sandbox::GrantError::NotOnThisOs`].
    Os,
    /// It contains, is or lies inside Papote's app data folder (a `${home}` around
    /// `%APPDATA%`), which no plugin may reach, read-only included (decided 2026-11-15):
    /// [`super::sandbox::GrantError::AppDataReachable`]. The plugin should name narrower
    /// roots (`${home}/.cargo`).
    AppData,
    /// `${workspace}` or a root under it, in a workspace that has no folder
    /// ([`crate::conversation::Workspace::folder`]): the plugin does not start there until the
    /// person sets one (wiki: Plugin sandbox › The workspace folder and the data folders).
    /// Judged only where a workspace is in hand ([`HostPlace::workspace_has_folder`]).
    NoFolder,
    /// `${home}` or a root under it, on a machine the server knows has no home folder
    /// ([`HostHome::Missing`]): the start would fail to resolve it
    /// ([`super::sandbox::GrantError::Unresolved`]).
    NoHome,
}

/// What the server knows of `${home}`. "Not known" and "known to be absent" differ: only the
/// second makes a `${home}` root unusable ([`UnusableReason::NoHome`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostHome {
    /// The caller does not know (no sandbox configured, a core-only fake): no `${home}` root
    /// is judged.
    Unknown,
    /// The machine has no home folder: a wasm plugin naming `${home}` cannot start.
    Missing,
    /// The home folder, absolute.
    At(PathBuf),
}

impl From<Option<PathBuf>> for HostHome {
    /// The home as the server resolved it at launch, where `None` means the machine has none.
    fn from(home: Option<PathBuf>) -> Self {
        home.map_or(Self::Missing, Self::At)
    }
}

/// Where Papote runs, as far as judging roots needs: the OS, the app data folder, the home
/// (`${home}`) and, for one workspace, whether it has a folder (`${workspace}`). Known to the
/// server (`--data-dir`, the environment, the workspace's record), handed to the core through
/// [`super::PluginHost::place`]; nothing here reads the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPlace {
    /// The OS family Papote runs on.
    pub os: HostOs,
    /// The app's data folder, absolute; `None` when unknown (no root is judged against it).
    pub app_data: Option<PathBuf>,
    /// `${home}`: known, known to be absent, or not known.
    pub home: HostHome,
    /// Whether the workspace the roots are shown for has a folder; `None` when no workspace is
    /// in hand (the store page, `plugin.details`), so no `${workspace}` root is judged.
    pub workspace_has_folder: Option<bool>,
}

impl HostPlace {
    /// This build's OS, with no folder known and no workspace: judges only the OS rule.
    pub fn os_only() -> Self {
        Self {
            os: HostOs::current(),
            app_data: None,
            home: HostHome::Unknown,
            workspace_has_folder: None,
        }
    }

    /// This place, judged for a workspace that has a folder or not.
    pub fn in_workspace(self, has_folder: bool) -> Self {
        Self {
            workspace_has_folder: Some(has_folder),
            ..self
        }
    }

    /// [`Self::unusable_roots`] for a plugin whose effective backend is `backend`: only a
    /// `wasm` backend starts in the sandbox that refuses these roots, so a native plugin (run
    /// as the person, unsandboxed) or one with no backend (nothing to start) gets none.
    pub fn unusable_for(
        &self,
        backend: Option<&Backend>,
        permissions: &Permissions,
    ) -> Vec<UnusableRoot> {
        self.unusable_for_kind(backend.map(Backend::kind), permissions)
    }

    /// [`Self::unusable_for`] given the backend kind alone: an added plugin is judged on the
    /// kind its grant recorded (what a start allows), not the manifest's current one.
    pub fn unusable_for_kind(
        &self,
        kind: Option<BackendKind>,
        permissions: &Permissions,
    ) -> Vec<UnusableRoot> {
        match kind {
            Some(BackendKind::Wasm) => self.unusable_roots(permissions),
            Some(BackendKind::Native) | None => Vec::new(),
        }
    }

    /// The `files.*` roots of `permissions`, as written and each once in manifest order
    /// (`read`, `write`, `cache`), that the plugin would fail to start with here, each with the
    /// first reason that holds (`os`, then `appData`, then `noHome`, then `noFolder`).
    ///
    /// Lexical, like the start's own check ([`super::sandbox::overlap`]); the runner checks
    /// again on resolved paths, so a root that reaches the app data only through a link is
    /// refused at start without being listed. Not judged: `${data}` and `${cache}` (the
    /// plugin's own folders, always allowed). `${workspace}` and roots under it are `noFolder`
    /// when the workspace is known to have no folder, else not judged (the folder itself is the
    /// person's choice). `${home}` and roots under it are `noHome` when the machine is known to
    /// have no home ([`HostHome::Missing`]), else judged only against the app data. Call after
    /// [`Permissions::validate`].
    ///
    /// The app data rule is the start's ([`super::root_paths::reaches_app_data`]), but no
    /// plugin's own folders are known here: a literal or `${home}` root inside the plugin's own
    /// `${data}` or `${cache}` is listed `appData` though the start allows it.
    pub fn unusable_roots(&self, permissions: &Permissions) -> Vec<UnusableRoot> {
        let files = &permissions.files;
        let mut out: Vec<UnusableRoot> = Vec::new();
        for root in files.read.iter().chain(&files.write).chain(&files.cache) {
            if out.iter().any(|u| &u.root == root) {
                continue;
            }
            let reason = if !root_usable_on(root, self.os) {
                Some(UnusableReason::Os)
            } else if self.reaches_app_data(root) {
                Some(UnusableReason::AppData)
            } else if self.home == HostHome::Missing
                && variable_of(root).is_some_and(|(v, _)| v == "${home}")
            {
                Some(UnusableReason::NoHome)
            } else if self.workspace_has_folder == Some(false)
                && variable_of(root).is_some_and(|(v, _)| v == "${workspace}")
            {
                Some(UnusableReason::NoFolder)
            } else {
                None
            };
            if let Some(reason) = reason {
                out.push(UnusableRoot {
                    root: root.clone(),
                    reason,
                });
            }
        }
        out
    }

    /// Whether the root, resolved lexically, lies inside, equals or contains the app data.
    fn reaches_app_data(&self, root: &str) -> bool {
        let Some(app_data) = &self.app_data else {
            return false;
        };
        let host = match variable_of(root) {
            Some(("${home}", rest)) => match &self.home {
                HostHome::At(home) => segments(rest).fold(home.clone(), |p, s| p.join(s)),
                HostHome::Unknown | HostHome::Missing => return false,
            },
            Some(_) => return false,
            None => PathBuf::from(root),
        };
        reaches_app_data(&host, app_data, &[], self.os)
    }
}
