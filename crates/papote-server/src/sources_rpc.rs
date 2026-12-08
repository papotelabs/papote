//! The params and results of the saved sources' methods (wiki: Updates and distribution ›
//! Methods and notifications): `plugin.sources`, `plugin.sourceCheck`, `plugin.sourceUpdate`,
//! `plugin.sourceMove`, `plugin.sourceRemove` and `plugin.updateSettings`. Their `-32002` errors carry
//! [`papote_core::plugin::sources_edit::SourceRefusal`]; `plugin.sources` answers
//! [`papote_core::plugin::sources_view::PluginSourcesResult`], `plugin.sourceUpdate` a
//! [`papote_core::plugin::sources_view::SourceView`] and `plugin.updateSettings` the
//! [`papote_core::plugin::sources::PluginUpdateSettings`].

use papote_core::plugin::names::PluginId;
use papote_core::plugin::sources::{PluginUpdatePolicy, SourceChannel, SourceId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `plugin.sources` params: none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSourcesParams {}

/// `plugin.sourceUpdate` params: change one source. An absent field is kept. The address and
/// the root cannot change: remove the source and add it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourceUpdateParams {
    /// The source.
    pub id: String,
    /// A new name; refused `built-in` for the Papote catalogue, `name-reserved` for one of
    /// Papote's own badges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// On or off. Off: not read, not listed, not updated from; its installed plugins stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub enabled: Option<bool>,
    /// The channel followed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub channel: Option<SourceChannel>,
    /// A new badge, or `null` for none. A new one is refused `badge-needs-confirmation`
    /// unless `confirmBadge`.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "present")]
    #[ts(optional, type = "string | null")]
    pub badge: Option<Option<String>>,
    /// The person confirmed that every plugin from the source shows the new badge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub confirm_badge: Option<bool>,
}

/// Tells a `badge` given as `null` (`Some(None)`) from an absent one (`None`, by `default`).
mod present {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        value: &Option<Option<String>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        value.as_ref().and_then(Option::as_ref).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Option<String>>, D::Error> {
        Option::<String>::deserialize(d).map(Some)
    }
}

/// `plugin.sourceMove` params: move a source in the priority order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSourceMoveParams {
    /// The source moved.
    pub id: String,
    /// The source it goes just before; `null` puts it last.
    pub before: Option<String>,
}

/// `plugin.sourceMove` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginSourceMoveResult {
    /// Every source's id, in the new priority order.
    pub order: Vec<SourceId>,
}

/// `plugin.sourceRemove` params: forget a source and delete its trust state. Refused
/// `built-in` for the Papote catalogue, which can only be turned off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSourceRemoveParams {
    /// The source.
    pub id: String,
}

/// `plugin.sourceRemove` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourceRemoveResult {
    /// The plugins whose active version came from it: they stay installed and keep running,
    /// and are no longer updated.
    pub installed_from: Vec<PluginId>,
    /// What could not be cleaned up now (removed at the next start).
    pub warnings: Vec<String>,
}

/// `plugin.updateSettings` params: the plugin update settings. An absent field is kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PluginUpdateSettingsParams {
    /// When an update is applied without asking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub policy: Option<PluginUpdatePolicy>,
    /// Check the sources when the server starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub check_at_start: Option<bool>,
    /// Check the sources once a day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub check_daily: Option<bool>,
}

/// `plugin.sourceCheck` params: check one source now, or every enabled one (**Check now**).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSourceCheckParams {
    /// The source; absent checks every enabled source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<String>,
}

/// `plugin.sourceCheck` result: none, at once; each source's end is a `plugin.sourcesChanged`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginSourceCheckResult {}
