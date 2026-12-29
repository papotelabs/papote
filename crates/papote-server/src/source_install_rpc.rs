//! The params and result of planning an install from a source (wiki: Updates and distribution ›
//! Installing from a source): `plugin.sourcePlan`. The plan it answers is confirmed with
//! `plugin.install { planId }`, as a file's; its `-32002` errors carry
//! [`papote_core::plugin::install_package::InstallRefusalData`], whose `source` cases are
//! [`papote_core::plugin::source_install::SourcePlanRefusal`].
//!
//! Who vouches for the package is [`PlanSource`]: its publisher and its "Reviewed by Papote" are
//! read from the source's signed record of the version planned, never from the package's
//! `plugin.json`, whose publisher anyone can write.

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
/// package's store page and logo, `origin` `source`), plus who vouches for it. The store page's
/// `publisher` is the package's own word, unverified; the publisher and the review a
/// confirmation names are `source`'s, from the signed record.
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
    /// means the install switches a file install to this source (only when the person asks, so
    /// the confirmation says so).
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
    /// The origin badge its plugins show (Papote when its root is the catalogue's); `null`
    /// for none.
    pub badge: Option<String>,
    /// The fingerprint of the key that vouched for the package, as recorded in
    /// `installed.json`.
    pub key_fingerprint: String,
    /// The publisher of the version planned, as the source's signed record names it: never the
    /// package's own manifest, which can claim any name. `null` when the record names none: the
    /// confirmation then says that the publisher is not verified.
    pub publisher: Option<String>,
    /// Papote's team reviewed the version planned ("Reviewed by Papote"): `true` only from the
    /// Papote catalogue, as its signed record says.
    pub reviewed: bool,
}
