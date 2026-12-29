//! The params and results of installing a plugin from a folder or a zip (wiki: Updates and
//! distribution › Installing from a folder or a zip): `plugin.installPlan`, `plugin.install`,
//! `plugin.undoInstall` and `plugin.uninstall`. Their `-32002` errors carry
//! [`papote_core::plugin::install_package::InstallRefusalData`].

use crate::plugin_rpc::PluginAssetResult;
use papote_core::ids::InstallPlanId;
use papote_core::plugin::details::PluginDetails;
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_package::InstallFromMode;
use papote_core::plugin::install_plan::{InstallKind, InstallPlan};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::reload::{HeldBackIn, UngrantedPermissions};
use papote_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `plugin.installPlan` params: read the folder or zip at `path` (as the file dialog gave it)
/// and say what installing it would do. Nothing is installed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginInstallPlanParams {
    /// A folder holding `plugin.json`, or a `.zip`.
    pub path: String,
    /// For a folder, what the person chose; a zip is always `copy`. `develop` is refused
    /// `-32002` `not-built`.
    pub mode: InstallFromMode,
}

/// `plugin.installPlan` result: the install view's content, and the id to confirm it with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginInstallPlanResult {
    /// Give it to `plugin.install` within `expiresInMs`. The package read is kept under it,
    /// so installing does not read the folder or zip again.
    pub plan_id: InstallPlanId,
    /// When the plan and its package are dropped if not installed, by the **server's** clock:
    /// not to be compared with the browser's, which may differ (a hosted server, a clock
    /// set wrong). The view counts `expiresInMs` from when the answer arrived.
    pub expires_at: Timestamp,
    /// How long from this answer the plan is kept, in milliseconds: the time the install view
    /// counts down from when it receives it, so neither clock is read against the other.
    pub expires_in_ms: u32,
    /// What installing would do: `kind` (new, update, reinstall, downgrade), `replaces`, the
    /// permission diff, conflicts, `shadowedByLocal` and the `problems` that block it.
    pub plan: InstallPlan,
    /// The package's store page, as `plugin.details` gives one for a plugin found: name,
    /// version, publisher, description, permissions, requires (each with whether it is met).
    /// Its images other than the logo cannot be fetched: the plugin is not found yet. Read from
    /// the package itself: its `publisher` is the package's own word, unverified (a plan from a
    /// source names the signed one in `source.publisher`).
    pub details: PluginDetails,
    /// The logo `details.logo` names, read now; `null` when there is none or it is unusable.
    pub logo: Option<PluginAssetResult>,
    /// What is recorded: `file` with the path picked, made absolute ("From a file").
    pub origin: InstallOrigin,
}

/// `plugin.install` params: the plan the person confirmed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PluginInstallParams {
    /// As `plugin.installPlan` gave it. Used once: applied or refused, the plan is gone.
    pub plan_id: InstallPlanId,
}

/// `plugin.install` and `plugin.undoInstall` result: the version that is active now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginInstallResult {
    /// The plugin.
    pub plugin: PluginId,
    /// Its active version now.
    pub version: String,
    /// For `plugin.install`, the plan's kind; `null` for `plugin.undoInstall`.
    pub kind: Option<InstallKind>,
    /// Per workspace the plugin is added to, what the new version asks for beyond the grant
    /// there: confirm each with `plugin.grantNew`, as after a Reload. Empty when a local
    /// plugin of its id shadows it (nothing it runs changed).
    pub ungranted: Vec<UngrantedPermissions>,
    /// The workspaces where the version active now does not run under the grant there, each
    /// with why and what to do: the grant was given to the copy installed from another place
    /// ([`PluginReload::held_back`](papote_core::plugin::reload::PluginReload::held_back)).
    /// Always sent; optional in TypeScript only so older callers type.
    #[serde(default)]
    #[ts(as = "Option<Vec<HeldBackIn>>", optional)]
    pub held_back: Vec<HeldBackIn>,
    /// What could not be cleaned up (removed at the next start).
    pub warnings: Vec<String>,
}

/// `plugin.undoInstall` params: go back to the version kept for **Undo**.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginUndoInstallParams {
    /// The plugin's id.
    pub plugin: String,
}

/// `plugin.uninstall` params: remove every installed version of the plugin from disk. Refused
/// `-32002` `in-use` while workspaces have it added: remove it there first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginUninstallParams {
    /// The plugin's id.
    pub plugin: String,
}

/// `plugin.uninstall` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginUninstallResult {
    /// What could not be removed now (removed at the next start).
    pub warnings: Vec<String>,
}
