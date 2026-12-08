//! What the remote listing and the update offers are made from: each enabled source's last
//! verified index (`plugin-sources/<id>/index.json`, written by [`crate::source_checks`]) and
//! `installed.json`, read into the core's [`ListingSource`]s. Nothing is fetched: the index is
//! what the last check verified.
//!
//! A source is **healthy** when its row is `ok` and its index is for the channel it follows;
//! any other lists only the plugins installed from it and offers nothing.

use crate::installed_methods::InstalledPlugins;
use crate::rpc::{RpcError, codes};
use crate::source_gate::usable_while_off;
use crate::sources_methods::PluginSources;
use papote_artifacts::client::index::{IndexedVersion, SourceIndex};
use papote_artifacts::client::read_index;
use papote_artifacts::record::Channel;
use papote_core::plugin::install::InstalledIndex;
use papote_core::plugin::mark;
use papote_core::plugin::remote::{
    Listing, ListingSource, ListingVersion, RemoteCard, RemotePlugin, remote_list,
};
use papote_core::plugin::sources::{SavedSource, SourceChannel, SourceId};
use papote_core::plugin::sources_view::SourceState;
use papote_core::time::Timestamp;
use std::collections::{BTreeMap, BTreeSet};

/// One enabled source as the listing reads it.
pub(crate) struct EnabledSource {
    /// Its saved entry.
    pub source: SavedSource,
    /// Its row is `ok` now.
    pub healthy: bool,
}

/// The sources read for a listing, in priority order, and when one was last checked.
pub(crate) struct ReadListing {
    /// Each enabled source that has an index.
    pub sources: Vec<ListingSource>,
    /// The latest `lastChecked` of the enabled sources.
    pub checked_at: Option<Timestamp>,
    /// The person's name of each source listed, by id (its row of `plugin.sources`).
    pub names: BTreeMap<SourceId, String>,
}

/// The enabled sources in priority order, each with whether its row is `ok` now (off sources
/// and the catalogue of a build that cannot read it are left out), and every saved source's id.
pub(crate) async fn enabled(
    sources: &PluginSources,
) -> Result<(Vec<EnabledSource>, Vec<SourceId>), RpcError> {
    let store = sources.store.clone();
    let read = tokio::task::spawn_blocking(move || store.read())
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
    let known = read.file.order();
    let mut out = Vec::new();
    for source in &read.file.sources {
        // Each row made from its own source: never another's health.
        let Some(view) = read.file.view(source.id.as_str(), &sources.catalogue) else {
            continue;
        };
        let state = sources.checks.with_health(view).state;
        if matches!(state, SourceState::Off | SourceState::NotConfigured) {
            continue;
        }
        out.push(EnabledSource {
            healthy: state == SourceState::Ok,
            source: source.clone(),
        });
    }
    Ok((out, known))
}

/// Each enabled source's last index, as the core reads it. With `remote_on` false
/// (`remoteMarketplace` off) only the sources read from a folder are listed
/// ([`usable_while_off`]); the network sources' indexes are left out.
pub(crate) async fn read_listing(
    sources: &PluginSources,
    remote_on: bool,
) -> Result<ReadListing, RpcError> {
    let mut listed = Vec::new();
    let mut checked_at = None;
    let mut names = BTreeMap::new();
    for read in enabled(sources).await?.0 {
        if !remote_on && !usable_while_off(read.source.kind) {
            continue;
        }
        checked_at = checked_at.max(read.source.last_checked);
        let state_dir = sources.store.state_dir(&read.source.id);
        let Some(index) = read_index(&state_dir).await else {
            continue;
        };
        let usable = read.healthy && same_channel(index.channel, read.source.channel);
        names.insert(read.source.id.clone(), read.source.name.clone());
        listed.push(listing_source(read.source, usable, &index));
    }
    Ok(ReadListing {
        sources: listed,
        checked_at,
        names,
    })
}

/// `installed.json` and the ids local folders hold; empty without an app data folder.
pub(crate) async fn installed_now(
    installed: Option<&InstalledPlugins>,
) -> Result<(InstalledIndex, BTreeSet<String>), RpcError> {
    let Some(installed) = installed.cloned() else {
        return Ok(Default::default());
    };
    let local = installed.local.clone();
    let loaded = tokio::task::spawn_blocking(move || installed.store.load())
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
    Ok((loaded.index, local))
}

/// The plugins the enabled sources offer, merged as the Marketplace lists them (the core's
/// [`remote_list`]), and the name of each source listed. With no app data folder (`sources`
/// `None`) nothing is offered. `remote_on` is `remoteMarketplace` ([`read_listing`]). Shared by
/// `plugin.remoteList` and the agent's `papote.search_plugins`
/// ([`crate::plugin_offers::SourceOffers`]), so both see the same list.
pub(crate) async fn remote_plugins(
    sources: Option<&PluginSources>,
    installed: Option<&InstalledPlugins>,
    remote_on: bool,
) -> Result<(Vec<RemotePlugin>, BTreeMap<SourceId, String>), RpcError> {
    let Some(sources) = sources else {
        return Ok(Default::default());
    };
    let read = read_listing(sources, remote_on).await?;
    let (installed, local) = installed_now(installed).await?;
    let plugins = remote_list(&Listing {
        sources: &read.sources,
        installed: &installed,
        local: &local,
        papote_version: crate::PAPOTE_VERSION,
    });
    Ok((plugins, read.names))
}

fn same_channel(index: Channel, followed: SourceChannel) -> bool {
    matches!(
        (index, followed),
        (Channel::Stable, SourceChannel::Stable) | (Channel::Beta, SourceChannel::Beta)
    )
}

fn listing_source(source: SavedSource, usable: bool, index: &SourceIndex) -> ListingSource {
    ListingSource {
        id: source.id,
        usable,
        plugins: index
            .plugins
            .iter()
            .filter(|(_, p)| !p.versions.is_empty())
            .map(|(id, p)| (id.clone(), p.versions.iter().map(listing_version).collect()))
            .collect(),
        yanked: index
            .plugins
            .iter()
            .filter(|(_, p)| !p.yanked.is_empty())
            .map(|(id, p)| (id.clone(), p.yanked.clone()))
            .collect(),
    }
}

fn listing_version(v: &IndexedVersion) -> ListingVersion {
    ListingVersion {
        version: v.version.clone(),
        papote: v.papote.clone(),
        published: v
            .published
            .as_deref()
            .and_then(|t| t.parse::<jiff::Timestamp>().ok())
            .map(|t| Timestamp(t.as_millisecond())),
        security: v.security,
        card: RemoteCard {
            name: v.card.name.clone(),
            description: v.card.description.clone(),
            category: v.card.category.clone(),
            publisher: v.card.publisher.clone(),
            keywords: v.card.keywords.clone(),
            icon: v.card.icon.clone(),
            // Re-checked: the index is a file on disk, not trusted either.
            mark: v.card.mark.clone().and_then(|m| mark::read(m).ok()),
            experimental: v.card.experimental,
        },
        has_logo: v.logo.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_artifacts::client::index::{IndexedCard, IndexedFile};
    use serde_json::json;

    fn indexed(mark: Option<serde_json::Value>) -> IndexedVersion {
        IndexedVersion {
            version: "1.0.0".into(),
            channel: Channel::Stable,
            package: IndexedFile {
                target: "plugins/wiki/1.0.0/wiki.zip".into(),
                length: 1,
                sha256: "0".repeat(64),
            },
            papote: None,
            published: None,
            security: false,
            card: IndexedCard {
                mark,
                ..IndexedCard::default()
            },
            logo: None,
        }
    }

    #[test]
    fn the_index_mark_reaches_the_remote_card_and_a_bad_one_is_dropped() {
        let good = json!({
            "colouring": "fig",
            "pieces": [{ "tone": "ink", "points": [[0.0, 0.0], [16.0, 0.0], [8.0, 8.0]] }]
        });
        let card = listing_version(&indexed(Some(good))).card;
        let mark = card.mark.expect("a good mark is carried");
        assert_eq!(mark.pieces.len(), 1);
        assert_eq!(mark.pieces[0].points[2], [8.0, 8.0]);

        // An index edited on disk: re-checked here, never failing the listing.
        let bad = json!({ "colouring": "fig", "pieces": [] });
        assert_eq!(listing_version(&indexed(Some(bad))).card.mark, None);
        assert_eq!(listing_version(&indexed(None)).card.mark, None);
    }
}
