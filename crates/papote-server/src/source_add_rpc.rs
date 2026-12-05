//! The params and results of adding a source (wiki: Updates and distribution › Trust,
//! fingerprint and badges; the Add a source form): `plugin.sourceProbe` reads a repository's
//! root and says what adding it would grant, trusting nothing; `plugin.sourceAdd` saves it once
//! the person confirmed the root's fingerprint and, when it grants one, its badge. Their
//! `-32002` errors carry [`papote_core::plugin::sources_edit::SourceRefusal`];
//! `plugin.sourceAdd` answers a [`papote_core::plugin::sources_view::SourceView`].

use papote_core::plugin::sources::{SourceChannel, SourceKind, SourceProblem};
use papote_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `plugin.sourceProbe` params: a repository to look at before adding it. Nothing is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginSourceProbeParams {
    /// What it would be added as; not `papote-catalogue` (built in) nor `local-folder` (it has
    /// no root: add it directly).
    pub kind: SourceKind,
    /// An https URL (plain http is refused) or, for an offline export, an absolute folder.
    pub address: String,
    /// The text of a `root.json` the publisher gave the person; absent, the root is fetched
    /// from `<address>/metadata/1.root.json` (trust on first use).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub root: Option<String>,
}

/// `plugin.sourceProbe` result: the root to confirm, and how the repository read against it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourceProbeResult {
    /// The root's fingerprint, in groups of four hex digits: the person checks it against the
    /// one its publisher gives, and `plugin.sourceAdd` must be given it back.
    pub fingerprint: String,
    /// The root's version.
    #[ts(type = "number")]
    pub root_version: u64,
    /// When the root expires.
    pub root_expires: Timestamp,
    /// The root was fetched from the address now, rather than given.
    pub fetched: bool,
    /// A name for the form to start from: the address's host, or the folder's name.
    pub suggested_name: String,
    /// The badge the root grants whatever the source is named: "Papote" when it is the Papote
    /// catalogue's root (row 203 D13); `null` for none. Adding it then needs `confirmBadge`.
    pub badge: Option<String>,
    /// What loading the repository against the root found wrong; `null` when it verified.
    /// The source can still be added: its row then shows the problem until a check passes.
    pub problem: Option<SourceProblem>,
    /// Why, for the person, when there is a problem.
    pub message: Option<String>,
    /// How many plugins it offers on the stable channel, when it verified.
    pub plugin_count: Option<u32>,
}

/// `plugin.sourceAdd` params: save a source. Its id is a slug of its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourceAddParams {
    /// What it is; not `papote-catalogue`.
    pub kind: SourceKind,
    /// The person's name for it; refused `name-reserved` for one of Papote's own badges.
    pub name: String,
    /// An https URL, or an absolute folder for an offline export or a local folder.
    pub address: String,
    /// The fingerprint `plugin.sourceProbe` showed and the person confirmed; required but for a
    /// local folder. The root is read again: one with another fingerprint is refused
    /// `root-changed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub root_fingerprint: Option<String>,
    /// The `root.json` text given to `plugin.sourceProbe`, if one was; absent, it is fetched
    /// again from the address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub root: Option<String>,
    /// The channel followed; `stable` by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub channel: Option<SourceChannel>,
    /// The origin badge of its plugins; absent, `null` or empty for none. Refused
    /// `badge-not-allowed` on a local folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "string | null")]
    pub badge: Option<String>,
    /// The person confirmed that every plugin from it shows its badge: the one given, or the
    /// one its root grants. Without it such a source is refused `badge-needs-confirmation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub confirm_badge: Option<bool>,
}
