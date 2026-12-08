//! The update offers (wiki: Updates and distribution › Updates and the policy): for each
//! installed plugin, the version its own source offers above the active one, as
//! `plugin.updates` answers and `plugin.updatesChanged` announces. Pure: the server hands the
//! same [`Listing`] as `plugin.remoteList` reads, after each source check and each change of
//! `installed.json`.
//!
//! **Rules:**
//! - **Own source only:** a plugin whose active version came from a source (`origin: source`)
//!   is offered what that source lists, whatever the priority order says. A file install or a
//!   recovered one is never offered an update (row 202 D4), nor a plugin whose source is off,
//!   removed or has a problem (row 203 D8).
//! - **The offered version** is the highest whose `papote` range accepts the running Papote,
//!   above the active one; yanked versions are never listed. A downgrade is never offered.
//! - **Compatibility with other plugins** (`requires`, dependents, conflicts) is not resolved
//!   here: row 203 D10 leaves it to the plan an Update makes, which refuses what does not fit.
//! - **`security`**: a version between the active one (excluded) and the offered one
//!   (included) is flagged a security fix: taking the offer takes that fix.
//! - **`activeYanked`**: the source lists the active version as withdrawn. It is said on an
//!   offer; a withdrawn version with nothing newer to offer makes no offer and is listed in
//!   `withdrawn` instead ([`withdrawn_versions`]), never in both.
//! - **A local copy** shadowing the plugin changes nothing: the update is offered as usual.

use super::install::InstallOrigin;
use super::names::PluginId;
use super::remote::{Listing, ListingSource, ListingVersion, fits};
use super::semver::Version;
use super::sources::SourceId;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification sent to every window when the set of offers changed (one added,
/// gone, or its version or flags changed): read `plugin.updates` again.
pub const PLUGIN_UPDATES_CHANGED: &str = "plugin.updatesChanged";

/// How far an offer moves a plugin, by semver: the auto-update policy's "patch" is `patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UpdateChange {
    /// Same major and minor.
    Patch,
    /// Same major, a higher minor.
    Minor,
    /// A higher major.
    Major,
}

/// One installed plugin's update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateOffer {
    /// The plugin.
    pub plugin: PluginId,
    /// Its active version.
    pub installed: String,
    /// The version offered: `plugin.sourcePlan { source, plugin, version: offered }`.
    pub offered: String,
    /// Its own source, the one the active version came from.
    pub source: SourceId,
    /// A version taken by this offer is a security fix.
    pub security: bool,
    /// How far it moves the plugin.
    pub change: UpdateChange,
    /// The source withdrew the active version ("its publisher withdrew <installed>").
    pub active_yanked: bool,
    /// The server will apply this offer itself (row 203 D22): the policy takes it, and its plan
    /// is not known to need the person. Marked by the server after the offers are worked out
    /// ([`super::auto_update::mark_automatic`]); a plan found to add a permission clears it. The
    /// shell leaves such an offer out of the "N updates available" digest: the bell entry with
    /// Undo tells the person. `false` when absent (an older server).
    #[serde(default)]
    pub automatic: bool,
}

/// An installed plugin whose active version its own source withdrew, with nothing newer to
/// offer: the user is told it is withdrawn, but there is no update to take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WithdrawnVersion {
    /// The plugin.
    pub plugin: PluginId,
    /// Its active version, the one withdrawn.
    pub version: String,
    /// Its own source, the one that withdrew it.
    pub source: SourceId,
}

/// `plugin.updates` params: none; an unknown field is refused, as every method does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginUpdatesParams {}

/// `plugin.updates` result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginUpdatesResult {
    /// Every offer, by plugin id.
    pub offers: Vec<UpdateOffer>,
    /// Active versions their own source withdrew for which there is no offer (a withdrawn
    /// version with an offer is that offer, flagged `activeYanked`, and is not repeated here).
    pub withdrawn: Vec<WithdrawnVersion>,
    /// When a source was last checked (the latest `lastChecked` of the enabled sources);
    /// `null` before any check.
    pub checked_at: Option<Timestamp>,
    /// The check at start has ended, or none will run (row 203 D21): what is listed is all the
    /// news the boot will have, so the shell may fold it into one digest. `false` until then;
    /// `plugin.updatesChanged` is sent when it turns `true`, even when nothing else changed.
    /// Always `true` while a flag keeps plugin updates off. `false` when absent (an older
    /// server), which the shell reads as "settled" after its own wait.
    #[serde(default)]
    pub settled: bool,
}

/// `plugin.updatesChanged` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "PluginUpdatesChangedParams")]
pub struct PluginUpdatesChanged {
    /// How many things there are to tell now: offers plus withdrawn versions with no offer.
    pub count: u32,
}

/// The healthy own source of each installed plugin whose active version came from a source,
/// with the plugin's id and active version.
fn own_sources<'a>(
    listing: &'a Listing<'_>,
) -> impl Iterator<Item = (&'a PluginId, &'a str, &'a ListingSource)> {
    listing.installed.plugins.iter().filter_map(|(id, plugin)| {
        let record = plugin.active_version()?;
        let InstallOrigin::Source { id: own, .. } = &record.origin else {
            return None;
        };
        let source = listing
            .sources
            .iter()
            .find(|s| s.usable && s.id.as_str() == own)?;
        Some((id, plugin.active.as_str(), source))
    })
}

/// The offers (see the module), by plugin id.
pub fn update_offers(listing: &Listing<'_>) -> Vec<UpdateOffer> {
    own_sources(listing)
        .filter_map(|(id, active, source)| offer(source, id, active, listing.papote_version))
        .collect()
}

/// The active versions withdrawn by their own source with no offer to replace them, by plugin
/// id: what `plugin.updates` says besides the offers.
pub fn withdrawn_versions(listing: &Listing<'_>) -> Vec<WithdrawnVersion> {
    own_sources(listing)
        .filter(|(id, active, source)| {
            is_yanked(source, id, active)
                && offer(source, id, active, listing.papote_version).is_none()
        })
        .map(|(id, active, source)| WithdrawnVersion {
            plugin: id.clone(),
            version: active.to_owned(),
            source: source.id.clone(),
        })
        .collect()
}

/// Whether `source` lists `active` of `id` as withdrawn.
fn is_yanked(source: &ListingSource, id: &PluginId, active: &str) -> bool {
    let Some(current) = Version::parse(active) else {
        return false;
    };
    source.yanked.get(id.as_str()).is_some_and(|withdrawn| {
        withdrawn
            .iter()
            .any(|w| Version::parse(w).as_ref() == Some(&current))
    })
}

/// The update `source` offers of `id` above its `active` version (see the module); also the
/// listing's update badge ([`super::remote`]), so both say the same.
pub(super) fn offer(
    source: &ListingSource,
    id: &PluginId,
    active: &str,
    papote: &str,
) -> Option<UpdateOffer> {
    let current = Version::parse(active)?;
    let above: Vec<(Version, &ListingVersion)> = source
        .plugins
        .get(id.as_str())?
        .iter()
        .filter_map(|v| Version::parse(&v.version).map(|parsed| (parsed, v)))
        .filter(|(parsed, _)| *parsed > current)
        .collect();
    let (offered, version) = above
        .iter()
        .filter(|(_, v)| fits(v, papote))
        .max_by(|a, b| a.0.cmp(&b.0))?;
    let security = above.iter().any(|(v, l)| l.security && v <= offered);
    let active_yanked = is_yanked(source, id, active);
    Some(UpdateOffer {
        plugin: id.clone(),
        installed: active.to_owned(),
        offered: version.version.clone(),
        source: source.id.clone(),
        security,
        change: change(&current, offered),
        active_yanked,
        automatic: false,
    })
}

fn change(from: &Version, to: &Version) -> UpdateChange {
    match (to.major() != from.major(), to.minor() != from.minor()) {
        (true, _) => UpdateChange::Major,
        (false, true) => UpdateChange::Minor,
        (false, false) => UpdateChange::Patch,
    }
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
