//! The params of the remote listing's methods (wiki: Updates and distribution › Methods and
//! notifications): `plugin.remoteList`, which answers
//! [`papote_core::plugin::remote::PluginRemoteListResult`], and `plugin.remoteLogo`, which
//! answers a [`crate::plugin_rpc::PluginAssetResult`] or `null`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `plugin.remoteList` params: none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginRemoteListParams {}

/// `plugin.remoteLogo` params: the logo of one version a source lists, as a listed card names
/// it (`source`, `id`, `version` with `hasLogo`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginRemoteLogoParams {
    /// The source.
    pub source: String,
    /// The plugin's id.
    pub plugin: String,
    /// The version.
    pub version: String,
}
