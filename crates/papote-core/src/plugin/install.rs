//! Installed plugins (wiki: Updates and distribution › Installed plugins): the record of what is
//! installed under `<app data>/plugins/`, as `installed.json` holds it, and where a plugin the
//! catalogue found came from, as the shell reads it.
//!
//! Pure data: the files are read and written by `papote-plugin-host` (`installed`), which keeps
//! each version unpacked and read-only in `plugins/<id>/<version>/`. The rules of an install
//! (what it would do, what it is refused for) are in [`super::install_plan`].
//!
//! **Invariants of [`InstalledIndex`]** ([`InstalledIndex::check`]): every plugin's `active`
//! version, and its `previous` when set, has an entry in its `versions`, and `previous` differs
//! from `active`. Every version is semver, as it names a folder. An install keeps only those two versions: the rest are pruned.

use super::names::PluginId;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// The format of `installed.json` this build writes. A file of another format is read as
/// unreadable and rebuilt from the version folders.
pub const INSTALLED_FORMAT: u32 = 1;

/// `plugins/installed.json`: every plugin installed in this instance, by id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InstalledIndex {
    /// [`INSTALLED_FORMAT`].
    pub format: u32,
    /// Each installed plugin.
    pub plugins: BTreeMap<PluginId, InstalledPlugin>,
}

impl Default for InstalledIndex {
    fn default() -> Self {
        Self {
            format: INSTALLED_FORMAT,
            plugins: BTreeMap::new(),
        }
    }
}

impl InstalledIndex {
    /// Whether the index holds to its invariants (see the module); the fault otherwise. A file
    /// that parses but fails this is treated as unreadable.
    pub fn check(&self) -> Result<(), String> {
        if self.format != INSTALLED_FORMAT {
            return Err(format!("format {} is not {INSTALLED_FORMAT}", self.format));
        }
        for (id, p) in &self.plugins {
            // Each version names a folder, `plugins/<id>/<version>/`: semver only, so never
            // empty, `..`, a separator or a drive.
            for version in p.versions.keys() {
                super::semver::check_version(version).map_err(|e| format!("{id}: {e}"))?;
            }
            if !p.versions.contains_key(&p.active) {
                return Err(format!("{id}: active version {} has no entry", p.active));
            }
            if let Some(previous) = &p.previous {
                if previous == &p.active {
                    return Err(format!("{id}: previous version is the active one"));
                }
                if !p.versions.contains_key(previous) {
                    return Err(format!("{id}: previous version {previous} has no entry"));
                }
            }
        }
        Ok(())
    }

    /// The record of `id`.
    pub fn get(&self, id: &str) -> Option<&InstalledPlugin> {
        self.plugins
            .iter()
            .find(|(k, _)| k.as_str() == id)
            .map(|(_, p)| p)
    }
}

/// One installed plugin: the version that runs, the one kept for **Undo**, and each one's record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InstalledPlugin {
    /// The version the catalogue loads, from `plugins/<id>/<active>/`.
    pub active: String,
    /// The version **Undo** goes back to; `null` after a first install (or a reinstall of it).
    pub previous: Option<String>,
    /// Each version kept on disk: `active` and `previous`, nothing else.
    pub versions: BTreeMap<String, InstalledVersion>,
}

impl InstalledPlugin {
    /// The record of the active version.
    pub fn active_version(&self) -> Option<&InstalledVersion> {
        self.versions.get(&self.active)
    }
}

/// How one version came to be installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InstalledVersion {
    /// Where the package came from.
    pub origin: InstallOrigin,
    /// SHA-256, lowercase hex: of the package file when it was installed from one (a zip, a
    /// download), else of the unpacked tree (`papote-plugin-host`'s `tree_sha256`).
    pub checksum: String,
    /// When it was put in place.
    pub installed_at: Timestamp,
}

/// Where an installed version came from (wiki: Installing from a folder or a zip; Artifact
/// server). Shown as the plugin's origin badge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum InstallOrigin {
    /// A folder or a zip the person picked: its path as it was then ("From a file").
    File {
        /// The folder or the zip, as picked.
        path: String,
    },
    /// A source of the Marketplace (a catalogue, an offline export). Not installed from yet:
    /// no source exists before the artifact server.
    Source {
        /// The source's id.
        id: String,
        /// The fingerprint of the key that signed the package.
        key_fingerprint: String,
    },
    /// Found in `plugins/<id>/<version>/` when `installed.json` could not be read and was
    /// rebuilt from the folders: where it came from is no longer known.
    Recovered,
}

/// Where a plugin the catalogue found comes from, on `PluginView.origin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PluginOrigin {
    /// Read in place from a local folder (`--plugins-dir`, a debug build's `plugins/`): the
    /// "local" badge.
    Local {
        /// The installed plugin of the same id it hides (wiki: Local folders › Shadowing): the
        /// cards say so. `null` when none is installed.
        shadows: Option<ShadowedInstall>,
    },
    /// Run from its installed version folder.
    Installed {
        /// Where that version came from.
        origin: InstallOrigin,
        /// When it was installed.
        installed_at: Timestamp,
        /// The version **Undo** would go back to.
        previous: Option<String>,
    },
}

impl Default for PluginOrigin {
    /// A local plugin hiding nothing: every plugin before the installer.
    fn default() -> Self {
        PluginOrigin::Local { shadows: None }
    }
}

impl PluginOrigin {
    /// The origin of `plugin`'s active version.
    pub fn installed(plugin: &InstalledPlugin) -> Option<Self> {
        let v = plugin.active_version()?;
        Some(PluginOrigin::Installed {
            origin: v.origin.clone(),
            installed_at: v.installed_at,
            previous: plugin.previous.clone(),
        })
    }
}

/// The installed plugin a local one hides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ShadowedInstall {
    /// Its active version.
    pub version: String,
    /// Where that version came from.
    pub origin: InstallOrigin,
}

/// One installed plugin as `plugin.installed` lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InstalledEntry {
    /// Its id.
    pub id: PluginId,
    /// The version that runs (unless shadowed).
    pub active: String,
    /// The version **Undo** goes back to.
    pub previous: Option<String>,
    /// Each version kept, with its origin, checksum and date.
    pub versions: BTreeMap<String, InstalledVersion>,
    /// Whether a local folder's plugin of the same id hides it now.
    pub shadowed: bool,
}

/// `plugin.installed`'s answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PluginInstalledResult")]
pub struct PluginInstalled {
    /// Every installed plugin, by id.
    pub plugins: Vec<InstalledEntry>,
}
