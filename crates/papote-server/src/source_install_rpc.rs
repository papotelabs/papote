//! The params and result of planning an install from a source (wiki: Updates and distribution ›
//! Installing from a source): `plugin.sourcePlan`. The plan it answers is confirmed with
//! `plugin.install { planId }`, as a file's; its `-32002` errors carry
//! [`papote_core::plugin::install_package::InstallRefusalData`], whose `source` cases are
//! [`papote_core::plugin::source_install::SourcePlanRefusal`].

use crate::install_rpc::PluginInstallPlanResult;
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::sources::SourceId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `plugin.sourcePlan` params: download a plugin's package from a source and say what
/// installing it would do. Nothing is installed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSourcePlanParams {
    /// The source's id.
    pub source: String,
    /// The plugin's id.
    pub plugin: String,
    /// The version; by default the one the source offers (the highest that fits this Papote).
    #[serde(default)]
    #[ts(optional)]
    pub version: Option<String>,
}

/// `plugin.sourcePlan` result: what `plugin.installPlan` answers (the plan, its id, the
/// package's store page and logo, `origin` `source`), plus who vouches for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourcePlanResult {
    /// The plan, as for a file: confirm it with `plugin.install { planId }`.
    #[serde(flatten)]
    pub plan: PluginInstallPlanResult,
    /// The source downloaded from, for "Signed by <name>'s key (<fingerprint>)".
    pub source: PlanSource,
    /// The origin of the installed version the plan replaces, when one is installed: `file`
    /// means the install switches a file install to this source (row 202 D4: only when the
    /// person asks, so the confirmation says so).
    pub replaces_origin: Option<InstallOrigin>,
}

/// The source a plan's package came from, as its confirmation names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanSource {
    /// Its id.
    pub id: SourceId,
    /// Its name.
    pub name: String,
    /// The origin badge its plugins show (Papote when its root is the catalogue's, row 203
    /// D13); `null` for none.
    pub badge: Option<String>,
    /// The fingerprint of the key that vouched for the package, as recorded in
    /// `installed.json`.
    pub key_fingerprint: String,
}
