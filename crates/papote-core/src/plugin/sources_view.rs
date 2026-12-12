//! What the shell reads of the sources (wiki: Updates and distribution › Fetching, states and
//! what the person sees): each saved source as a row of Marketplace › Advanced › Sources, with
//! its state, and the `plugin.sourcesChanged` notification.
//!
//! The state is derived, never stored: `off` when turned off, `not-configured` for the Papote
//! catalogue of a build without its address and root, else what the last check found
//! (`unreachable`, `expired`, `untrusted`), `ok` once checked, and `checking` before the first
//! check ends.

use super::sources::{
    CATALOGUE_ID, PluginUpdateSettings, SavedSource, SourceChannel, SourceId, SourceKind,
    SourceProblem, SourcesFile, check_address,
};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification sent to every window when a source's list, order, settings or
/// state changed: read `plugin.sources` again.
pub const PLUGIN_SOURCES_CHANGED: &str = "plugin.sourcesChanged";

/// `plugin.sourcesChanged` params: none; the shell reads `plugin.sources` again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "PluginSourcesChangedParams")]
pub struct PluginSourcesChanged {}

/// The state of a source, as its row and the Marketplace show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SourceState {
    /// Loaded and verified at the last check.
    Ok,
    /// Not reachable since `since`.
    Unreachable,
    /// Its signatures expired: nothing is listed or installed from it.
    Expired,
    /// Its metadata did not verify: refused until it does or the source is removed.
    Untrusted,
    /// The Papote catalogue of a build with no address or root: nothing is fetched, and it
    /// is not a failure.
    NotConfigured,
    /// Turned off.
    Off,
    /// Not checked yet: its first check is under way or to come.
    Checking,
}

/// One source as Marketplace › Advanced › Sources lists it. The list's order is the
/// priority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceView {
    /// Never changes.
    pub id: SourceId,
    /// What it is.
    pub kind: SourceKind,
    /// Its name.
    pub name: String,
    /// Its https URL or folder; for the Papote catalogue, the build's address, `null` when
    /// the build has none.
    pub address: Option<String>,
    /// The channel followed.
    pub channel: SourceChannel,
    /// On or off.
    pub enabled: bool,
    /// The Papote catalogue: it can be turned off, never removed, renamed or rebadged.
    pub built_in: bool,
    /// Added by the command line or the app, not saved: it cannot be moved or removed.
    pub derived: bool,
    /// The origin badge of its plugins; `null` shows its name as plain text.
    pub badge: Option<String>,
    /// The fingerprint of its trusted root, in groups of four hex digits; `null` for a local
    /// folder, and for the Papote catalogue until its root is read.
    pub root_fingerprint: Option<String>,
    /// Its state now.
    pub state: SourceState,
    /// The date its state's line names, when known: when an `unreachable` run began, when an
    /// `expired` source's signatures lapsed, when an `ok` folder's copy was made ("made on").
    /// Not saved but for `unreachable`: known again after the next check.
    pub since: Option<Timestamp>,
    /// When it was last checked, whatever the outcome.
    pub last_checked: Option<Timestamp>,
    /// How many plugins it offers on its channel, as last verified; only when `ok`.
    pub plugin_count: Option<u32>,
    /// A sentence for the person about its state: why it is not configured, or what the last
    /// check refused or could not reach.
    pub message: Option<String>,
}

/// `plugin.sources` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSourcesResult {
    /// Every source, in priority order.
    pub sources: Vec<SourceView>,
    /// The plugin update settings.
    pub updates: PluginUpdateSettings,
}

/// What the build (or a debug build's `--catalogue-url` and `--catalogue-root`) gives of the
/// Papote catalogue: its addresses and its trusted `root.json`. Both are needed to read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogueConfig {
    /// The release repositories, which hold the plugins too, in the order they are tried as
    /// mirrors of one repository (`crates/release-repositories.json` in a release build, or
    /// `PAPOTE_RELEASE_URL`'s one address: [`crate::release_repositories`]). Empty: none.
    pub addresses: Vec<String>,
    /// The repository's `1.root.json`, embedded at build time.
    pub root: Option<Vec<u8>>,
}

/// What the catalogue's row says when the build has no address.
pub const NO_CATALOGUE_ADDRESS: &str = "This build has no catalogue address.";
/// What the catalogue's row says when the build has an address but no root.
pub const NO_CATALOGUE_ROOT: &str = "This build has no catalogue root to trust.";

impl CatalogueConfig {
    /// The address the catalogue's row shows: the first of [`Self::addresses`], the one the
    /// build prefers.
    pub fn address(&self) -> Option<&str> {
        self.addresses.first().map(String::as_str)
    }

    /// Why the catalogue cannot be read in this build, for the person; `None` when it can.
    /// Every address must be usable: a bad one is a mistake of the build, not a mirror down.
    pub fn not_configured(&self) -> Option<String> {
        if self.addresses.iter().all(|a| a.trim().is_empty()) {
            return Some(NO_CATALOGUE_ADDRESS.to_owned());
        }
        for address in &self.addresses {
            if let Err(e) = check_address(SourceKind::CompanyCopy, address) {
                return Some(format!("The catalogue address is unusable: {e}."));
            }
        }
        match self.root.as_deref() {
            Some(root) if !root.is_empty() => None,
            _ => Some(NO_CATALOGUE_ROOT.to_owned()),
        }
    }
}

impl SourcesFile {
    /// Every source as the shell lists it, in priority order.
    pub fn views(&self, catalogue: &CatalogueConfig) -> Vec<SourceView> {
        self.sources.iter().map(|s| view(s, catalogue)).collect()
    }

    /// The source `id` as the shell lists it.
    pub fn view(&self, id: &str, catalogue: &CatalogueConfig) -> Option<SourceView> {
        self.get(id).map(|s| view(s, catalogue))
    }
}

fn view(source: &SavedSource, catalogue: &CatalogueConfig) -> SourceView {
    let built_in = source.id.as_str() == CATALOGUE_ID;
    let not_configured = built_in.then(|| catalogue.not_configured()).flatten();
    let (state, since, message) = match (source.enabled, not_configured, source.problem) {
        (false, _, _) => (SourceState::Off, None, None),
        (true, Some(why), _) => (SourceState::NotConfigured, None, Some(why)),
        (true, None, Some(SourceProblem::Unreachable)) => {
            (SourceState::Unreachable, source.unreachable_since, None)
        }
        (true, None, Some(SourceProblem::Expired)) => (SourceState::Expired, None, None),
        (true, None, Some(SourceProblem::Untrusted)) => (SourceState::Untrusted, None, None),
        (true, None, None) if source.last_checked.is_some() => (SourceState::Ok, None, None),
        (true, None, None) => (SourceState::Checking, None, None),
    };
    SourceView {
        id: source.id.clone(),
        kind: source.kind,
        name: source.name.clone(),
        address: match built_in {
            true => catalogue.address().map(str::to_owned),
            false => source.address.clone(),
        },
        channel: source.channel,
        enabled: source.enabled,
        built_in,
        derived: false,
        badge: source.badge.clone(),
        root_fingerprint: source.root_fingerprint.clone(),
        state,
        since,
        last_checked: source.last_checked,
        plugin_count: None,
        message,
    }
}
