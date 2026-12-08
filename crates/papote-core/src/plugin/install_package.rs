//! Installing from a folder or a zip (wiki: Updates and distribution › Installing from a folder
//! or a zip): how the person asked to take a folder, why a package could not be read, what the
//! shell is told once an installed plugin changed, and what the host is told to swap in.
//!
//! Pure data. `papote-plugin-host` (`installed::package`) unpacks a zip or copies a folder into
//! a temporary candidate and refuses it with a [`PackageRefusal`]; the rules of the install
//! itself are in [`super::install_plan`].

use super::install::InstalledPlugin;
use super::install_plan::InstallRefusal;
use super::names::PluginId;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;

/// What to do with a folder the person picked. A zip is always installed as a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum InstallFromMode {
    /// **Install a copy**: a snapshot goes into `plugins/<id>/<version>/`; later edits to the
    /// folder change nothing.
    Copy,
    /// **Use this folder while I develop it**: the folder added as a Local folder source, run in
    /// place. Not an install: `plugin.installPlan` refuses it [`PackageRefusal::NotBuilt`], and
    /// the shell adds the folder with `plugin.sourceAdd` instead (wiki: Updates and
    /// distribution › Installing from a folder or a zip).
    Develop,
}

/// What a package entry was refused for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UnsafeEntry {
    /// Its path is absolute, names a drive, or climbs out with `..` (zip-slip).
    Outside,
    /// A symbolic link.
    Link,
    /// A device, a pipe or a socket.
    Device,
    /// A name no file may have here: not UTF-8, holding `:` or `\`, or a Windows device name
    /// (`CON`, `NUL`, `COM1`…).
    BadName,
    /// The same path twice, or a file where a folder is.
    Duplicate,
}

/// Why a folder or a zip could not be read as a plugin package. Also the `data` the shell
/// reads (`reason` names the case). Nothing was installed and no temporary folder is left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(
    tag = "reason",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PackageRefusal {
    /// Nothing is at the path.
    #[error("nothing is at {path}")]
    NotFound {
        /// As given.
        path: String,
    },
    /// The path is neither a folder nor a file.
    #[error("{path} is neither a folder nor a zip")]
    NotAPackage {
        /// As given.
        path: String,
    },
    /// The file is not a zip that can be read.
    #[error("this file is not a zip that can be read: {message}")]
    BadZip {
        /// The reader's words.
        message: String,
    },
    /// No `plugin.json` at the root of the zip or the folder, nor inside the zip's one top
    /// folder: "This zip holds no plugin: plugin.json was not found."
    #[error("this holds no plugin: plugin.json was not found")]
    NoManifest,
    /// An entry that could reach outside the package or is not a plain file or folder.
    #[error("{entry:?} cannot be unpacked safely ({kind:?})")]
    UnsafeEntry {
        /// The entry's name, as the zip writes it.
        entry: String,
        /// Why.
        kind: UnsafeEntry,
    },
    /// The package is bigger, unpacked, than Papote takes.
    #[error("it is over {limit} bytes unpacked")]
    TooLarge {
        /// The cap, in bytes.
        #[ts(type = "number")]
        limit: u64,
    },
    /// The package holds more entries than Papote takes.
    #[error("it holds over {limit} files and folders")]
    TooManyEntries {
        /// The cap.
        #[ts(type = "number")]
        limit: u64,
    },
    /// `plugin.json` is there but refused (the manifest's own error).
    #[error("its plugin.json is refused: {message}")]
    Manifest {
        /// Why, as the manifest check says it.
        message: String,
    },
    /// A file `plugin.json` names (the backend, a view, the logo, a screenshot, the guide…) is
    /// not in the package. Only the files it names are installed, so it would be missing.
    #[error("{path} is named by plugin.json but is not there")]
    MissingFile {
        /// Its path, relative to `plugin.json`, as the manifest writes it.
        path: String,
    },
    /// The folder or the zip could not be read (a permission, a file held open).
    #[error("it cannot be read: {message}")]
    Unreadable {
        /// The system's words.
        message: String,
    },
    /// A mode an install does not take: [`InstallFromMode::Develop`], which is a local-folder
    /// source (`plugin.sourceAdd`), not an install.
    #[error("using a folder in place is not built yet: install a copy instead")]
    NotBuilt {
        /// The mode asked for.
        mode: InstallFromMode,
    },
    /// The plan was applied already, or expired before it was: pick the package again.
    #[error("this install plan is no longer there: pick the folder or zip again")]
    PlanExpired,
}

/// The `data` of a `-32002` error of `plugin.installPlan`, `plugin.install`,
/// `plugin.undoInstall`, `plugin.uninstall` and `plugin.sourcePlan`: a rule of the install
/// refused it, the package could not be read, or its source could not be installed from. All
/// are tagged by `reason`, and no reason is in two.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum InstallRefusalData {
    /// A rule refused it.
    Rule(InstallRefusal),
    /// The package could not be read.
    Package(PackageRefusal),
    /// Its source could not be installed from (`plugin.sourcePlan`).
    Source(super::source_install::SourcePlanRefusal),
}

/// The server notification sent to every window once an installed plugin changed.
pub const PLUGIN_INSTALLED_CHANGED: &str = "plugin.installedChanged";

/// What happened to an installed plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum InstalledChange {
    /// Installed: new, an update, a reinstall or a downgrade.
    Installed,
    /// **Undo** went back to the version kept.
    Undone,
    /// Removed from disk.
    Uninstalled,
}

/// `plugin.installedChanged` params: the shell reads `plugin.installed` again and refreshes
/// the Marketplace. Open views of a plugin whose running version changed are reloaded on the
/// `plugin.reloaded` sent with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PluginInstalledChangedParams")]
pub struct PluginInstalledChanged {
    /// The plugin.
    pub plugin: PluginId,
    /// What happened.
    pub change: InstalledChange,
    /// Its active version now; `null` once uninstalled.
    pub version: Option<String>,
}

/// An installed plugin as it is on disk after a change, for the host to put in its catalogue
/// ([`super::PluginHost::swap_installed`]).
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledNow {
    /// The active version's folder, `plugins/<id>/<version>/`.
    pub dir: PathBuf,
    /// Its record, as `installed.json` holds it now.
    pub record: InstalledPlugin,
}
