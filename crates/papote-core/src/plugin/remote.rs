//! The remote listing (wiki: Updates and distribution › Priority, shadowing and the card): the
//! plugins the enabled sources offer, merged into one card per plugin id, as `plugin.remoteList`
//! answers. Pure: the server reads each source's last verified index and `installed.json`, and
//! hands them here as a [`Listing`].
//!
//! **Rules:**
//! - **Offered version**, within one source: the highest by semver whose `papote` range accepts
//!   the running Papote (no range: it fits; a range not understood: it does not, failing
//!   closed). With none that fits, the newest is listed `compatible: false` with its range.
//!   Versions of one id are never compared across sources.
//! - **Priority:** the first source in the order that offers an id is the card's; every other
//!   source offering it is an [`RemoteOffer`] ("Also in <source>"). Except for a plugin whose
//!   active version came from a source that lists it: that source is the card's, since the
//!   plugin updates from it alone, and a higher one is only an offer.
//! - **A source with a problem** (row 203 D8) lists no new plugin: only the plugins whose active
//!   version came from it, from its last index, marked `stale`, with no update.
//! - **Updates** come from the plugin's own source only, when it is healthy and its offered
//!   version fits and is above the active one. A file install is never updated by a catalogue
//!   (row 202 D4): the card says it is also available.
//! - **Publisher and review are bound to who signed them**: the card's and each offer's are
//!   their own source's record of the version listed; the installed copy's
//!   ([`RemoteInstalled::publisher`], [`RemoteInstalled::reviewed`]) are those of its active
//!   version, found by exact version among what its own source lists. Never joined by plugin id
//!   alone: a file, a recovered install, another source's copy or a version its source no longer
//!   lists has none, even when the catalogue reviews the same id. The publisher also needs the
//!   copy's `key_fingerprint` to be its source's root now ([`ListingSource::root_fingerprint`]):
//!   a source removed and added again under the same id with another key names none. The review
//!   does not: only the catalogue gives it, the one built-in source (id `papote`), which cannot
//!   be removed and added again, and a rotation of its root keeps the mark on installed copies.

use super::install::{InstallOrigin, InstalledIndex};
use super::mark::PluginMark;
use super::names::PluginId;
use super::semver::{Version, satisfies};
use super::sources::SourceId;
use super::updates::offer as update_offer;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// What the listing is made from.
#[derive(Debug, Clone, Copy)]
pub struct Listing<'a> {
    /// The enabled sources with an index, in priority order. An off source is left out.
    pub sources: &'a [ListingSource],
    /// `installed.json`.
    pub installed: &'a InstalledIndex,
    /// The ids read from local folders: a local copy runs instead of any installed one.
    pub local: &'a BTreeSet<String>,
    /// The running Papote's version.
    pub papote_version: &'a str,
}

/// One enabled source's last verified index.
#[derive(Debug, Clone, PartialEq)]
pub struct ListingSource {
    /// The source.
    pub id: SourceId,
    /// Healthy (state `ok`, its index for the channel it follows): it offers new plugins and
    /// updates. Otherwise only the plugins installed from it are listed.
    pub usable: bool,
    /// The fingerprint of the root its index verified against, as the artifacts client's
    /// `fingerprint` writes it (the same function, and format, that fills an install's
    /// [`InstallOrigin::Source`] `key_fingerprint`): the key that signs its records now. A source
    /// removed and added again under the same id with another key has another one.
    pub root_fingerprint: String,
    /// Its plugins by id (as the index writes it; an id that does not read is left out).
    pub plugins: BTreeMap<String, Vec<ListingVersion>>,
    /// The versions it withdrew (yanked), by plugin id: never listed, read only to tell an
    /// installed one it was withdrawn (`activeYanked`, [`super::updates`]).
    pub yanked: BTreeMap<String, Vec<String>>,
}

/// One version a source offers on its channel (yanked ones are never here).
#[derive(Debug, Clone, PartialEq)]
pub struct ListingVersion {
    /// Its semantic version; one that does not read is left out.
    pub version: String,
    /// The Papote versions it fits, when it says.
    pub papote: Option<String>,
    /// When it was published.
    pub published: Option<Timestamp>,
    /// A patch or security fix.
    pub security: bool,
    /// Its card.
    pub card: RemoteCard,
    /// It names a logo target (`plugin.remoteLogo`).
    pub has_logo: bool,
}

/// The card fields a source publishes with a version: a preview, the package's own manifest
/// is what an install shows. Each is checked by the reader, and absent when it did not hold.
// Not `Eq`: a mark's points are `f64`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteCard {
    /// The plugin's name.
    pub name: Option<String>,
    /// One line of description.
    pub description: Option<String>,
    /// Its catalogue category.
    pub category: Option<String>,
    /// Its publisher's name (never the badge, which is the source's).
    pub publisher: Option<String>,
    /// Its search keywords.
    pub keywords: Vec<String>,
    /// Its icon: a Lucide name or an `.svg` path in the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Its mark, the tangram tile drawn after the logo and before the icon; checked by the
    /// reader, absent when the index has none or it did not hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mark: Option<PluginMark>,
    /// Its manifest says experimental: hidden from search and proposals while
    /// `experimental_plugins` is off, unless it is added.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub experimental: bool,
    /// Papote's team reviewed it ("Reviewed by Papote"). Set by the reader only for a plugin
    /// listed from the Papote catalogue; `false` from any other source.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub reviewed: bool,
}

/// One plugin as the Marketplace lists it from the sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemotePlugin {
    /// Its id.
    pub id: PluginId,
    /// The card of the version listed.
    #[serde(flatten)]
    pub card: RemoteCard,
    /// The version listed: the one offered, or the newest when none fits (`compatible: false`).
    pub version: String,
    /// When that version was published (**Recently updated**); `null` sorts last.
    pub published: Option<Timestamp>,
    /// That version is a patch or security fix.
    pub security: bool,
    /// The Papote versions that version fits, when it says.
    pub papote: Option<String>,
    /// That version fits the running Papote: **Add** is off otherwise.
    pub compatible: bool,
    /// The source the card is from: by priority, or the plugin's own source when it is
    /// installed from one that lists it. Its name and badge are its row of `plugin.sources`.
    pub source: SourceId,
    /// The other sources offering it ("Also in <source> <version>"), in priority order.
    pub offers: Vec<RemoteOffer>,
    /// That version has a logo: `plugin.remoteLogo { source, plugin: id, version }`.
    pub has_logo: bool,
    /// From the last index of a source with a problem, listed only because the plugin is
    /// installed from it: nothing is offered from it until it is healthy again.
    pub stale: bool,
    /// A local folder holds this id: its copy runs instead ("A local copy is running
    /// instead").
    pub local_copy: bool,
    /// What is installed of it, if anything.
    pub installed: Option<RemoteInstalled>,
}

/// Another source's offer of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteOffer {
    /// The source.
    pub source: SourceId,
    /// Its offered version (or its newest, when none fits).
    pub version: String,
    /// That version fits the running Papote.
    pub compatible: bool,
    /// Papote's team reviewed that version: `true` only from the Papote catalogue.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub reviewed: bool,
}

/// The installed version of a listed plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteInstalled {
    /// The active version.
    pub version: String,
    /// Where it came from: a file (never replaced by a catalogue), a source (updated from it
    /// alone, even when it is off or removed: then nothing is offered), or recovered.
    pub origin: InstallOrigin,
    /// The version its own source offers above it, when that source is healthy and the
    /// version fits; `null` otherwise.
    pub update: Option<String>,
    /// The active version's publisher, as its own source's signed record names it; `null` when it
    /// came from no source, its source no longer lists that version, or that source's key now is
    /// not the one the copy came with.
    pub publisher: Option<String>,
    /// Papote's team reviewed the active version, and it came from the source whose review it is
    /// (the Papote catalogue).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub reviewed: bool,
}

/// `plugin.remoteList` result.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginRemoteListResult {
    /// Every plugin listed, by id.
    pub plugins: Vec<RemotePlugin>,
}

/// One source's choice for a plugin: the version listed and whether it fits.
struct Pick<'a> {
    source: &'a ListingSource,
    version: &'a ListingVersion,
    compatible: bool,
}

/// The listing (see the module), by plugin id.
pub fn remote_list(listing: &Listing<'_>) -> Vec<RemotePlugin> {
    let mut ids: BTreeSet<PluginId> = BTreeSet::new();
    for source in listing.sources {
        for id in source.plugins.keys() {
            if let Ok(id) = PluginId::parse(id) {
                ids.insert(id);
            }
        }
    }
    ids.into_iter().filter_map(|id| card(listing, id)).collect()
}

fn card(listing: &Listing<'_>, id: PluginId) -> Option<RemotePlugin> {
    let picks: Vec<Pick<'_>> = listing
        .sources
        .iter()
        .filter_map(|s| pick(s, id.as_str(), listing.papote_version))
        .collect();
    let active = listing.installed.get(id.as_str()).and_then(|p| {
        p.active_version()
            .map(|v| (p.active.clone(), v.origin.clone()))
    });
    let own: Option<String> = match &active {
        Some((_, InstallOrigin::Source { id: own, .. })) => Some(own.clone()),
        _ => None,
    };
    let chosen = picks
        .iter()
        .position(|p| own.as_deref() == Some(p.source.id.as_str()))
        .or_else(|| picks.iter().position(|p| p.source.usable))?;
    let main = &picks[chosen];
    let stale = !main.source.usable;
    let offers = picks
        .iter()
        .enumerate()
        .filter(|(i, p)| *i != chosen && p.source.usable)
        .map(|(_, p)| RemoteOffer {
            source: p.source.id.clone(),
            version: p.version.version.clone(),
            compatible: p.compatible,
            reviewed: p.version.card.reviewed,
        })
        .collect();
    let installed = active.map(|(version, origin)| {
        let from_main = own.as_deref() == Some(main.source.id.as_str());
        // The update `plugin.updates` offers, computed by the same rule.
        let update = (from_main && !stale)
            .then(|| update_offer(main.source, &id, &version, listing.papote_version))
            .flatten()
            .map(|offer| offer.offered);
        // The active version's own record, from its own source alone: never another source's
        // listing of the same id, nor the version the card shows.
        let signed = from_main
            .then(|| listed_version(main.source, &id, &version))
            .flatten();
        // The publisher only when the key that signs the source's records now is the one the
        // copy came with: a source removed and added again under the same id with another key
        // never names the publisher of a copy the first key signed.
        let same_key = matches!(&origin, InstallOrigin::Source { key_fingerprint, .. }
            if *key_fingerprint == main.source.root_fingerprint);
        RemoteInstalled {
            update,
            publisher: signed
                .filter(|_| same_key)
                .and_then(|v| v.card.publisher.clone()),
            // Not bound to the key: `reviewed` comes only from the catalogue (id `papote`), the
            // one built-in source, which cannot be removed and added again; a rotation of its
            // root must not take the mark off copies already installed.
            reviewed: signed.is_some_and(|v| v.card.reviewed),
            version,
            origin,
        }
    });
    Some(RemotePlugin {
        local_copy: listing.local.contains(id.as_str()),
        card: main.version.card.clone(),
        version: main.version.version.clone(),
        published: main.version.published,
        security: main.version.security,
        papote: main.version.papote.clone(),
        compatible: main.compatible,
        source: main.source.id.clone(),
        offers,
        has_logo: main.version.has_logo,
        stale,
        installed,
        id,
    })
}

/// `source`'s listing of `id` at exactly `version`, if it lists that one.
fn listed_version<'a>(
    source: &'a ListingSource,
    id: &PluginId,
    version: &str,
) -> Option<&'a ListingVersion> {
    source
        .plugins
        .get(id.as_str())?
        .iter()
        .find(|v| v.version == version)
}

/// What `source` lists of `id`: the highest version that fits, else its newest; `None` when it
/// has no version that reads.
fn pick<'a>(source: &'a ListingSource, id: &str, papote: &str) -> Option<Pick<'a>> {
    let versions = source.plugins.get(id)?;
    offered(versions, ListingVersion::offer, papote).map(|(version, compatible)| Pick {
        source,
        version,
        compatible,
    })
}

/// The version offered of one plugin among `versions` of one source, each read as its version
/// and its `papote` range: the highest by semver that fits the running Papote, else the newest
/// (`false`: it does not fit); `None` when no version reads. One rule for the listing, the
/// plan of an install from a source and the update badge, so they cannot drift apart.
pub(super) fn offered<'a, T>(
    versions: &'a [T],
    read: impl Fn(&T) -> (&str, Option<&str>),
    papote: &str,
) -> Option<(&'a T, bool)> {
    let mut parsed: Vec<(Version, &T)> = versions
        .iter()
        .filter_map(|v| Version::parse(read(v).0).map(|parsed| (parsed, v)))
        .collect();
    parsed.sort_by(|a, b| b.0.cmp(&a.0));
    match parsed.iter().find(|(_, v)| range_fits(read(v).1, papote)) {
        Some((_, v)) => Some((v, true)),
        None => parsed.first().map(|(_, v)| (*v, false)),
    }
}

impl ListingVersion {
    /// Its version and its `papote` range, as [`offered`] reads them.
    fn offer(&self) -> (&str, Option<&str>) {
        (&self.version, self.papote.as_deref())
    }
}

/// Whether `version` fits the running Papote ([`range_fits`]).
pub(super) fn fits(version: &ListingVersion, papote: &str) -> bool {
    range_fits(version.papote.as_deref(), papote)
}

/// Whether a version whose `papote` range is `range` fits the running Papote: no range fits; a
/// range not understood does not, failing closed.
pub(super) fn range_fits(range: Option<&str>, papote: &str) -> bool {
    range.is_none_or(|range| satisfies(range, papote) == Some(true))
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "remote_review_tests.rs"]
mod review_tests;
