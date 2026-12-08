//! The port through which the engine reads what the Marketplace offers beside the installed
//! plugins: the listing of the enabled sources (the built-in catalogue, the Papote catalogue,
//! the person's own), as `plugin.remoteList` answers it. `papote.search_plugins` reads it so the
//! agent finds a plugin by what it does instead of guessing an id.
//!
//! The server implements it over the same reading as `plugin.remoteList` (each enabled source's
//! last verified index, nothing fetched), so the agent and the Marketplace see the same list.

use super::remote::RemotePlugin;
use async_trait::async_trait;

/// One plugin the enabled sources offer, with the name of the source its card is from.
#[derive(Debug, Clone, PartialEq)]
pub struct OfferedPlugin {
    /// Its card, as the Marketplace lists it ([`super::remote::remote_list`]).
    pub plugin: RemotePlugin,
    /// The person's name of [`RemotePlugin::source`] (its row of `plugin.sources`).
    pub source_name: String,
}

/// What the enabled sources offer now.
#[async_trait]
pub trait PluginOffers: Send + Sync {
    /// The plugins the enabled sources list, one per id. A failed read is its reason, which the
    /// tool reports while still listing the installed plugins.
    async fn offered(&self) -> Result<Vec<OfferedPlugin>, String>;
}

/// No source at all (an engine not wired to a server, most tests): nothing is offered beyond
/// the installed plugins.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPluginOffers;

#[async_trait]
impl PluginOffers for NoPluginOffers {
    async fn offered(&self) -> Result<Vec<OfferedPlugin>, String> {
        Ok(Vec::new())
    }
}

/// A fixed listing, or a fixed failure, for tests.
#[cfg(any(test, feature = "fakes"))]
#[derive(Debug, Clone)]
pub struct FixedOffers(pub Result<Vec<OfferedPlugin>, String>);

#[cfg(any(test, feature = "fakes"))]
impl OfferedPlugin {
    /// A plugin `id` at version 1.0.0 that fits this Papote, offered by the source named
    /// `source_name`, with its card's `name` and `description`; not installed.
    ///
    /// # Panics
    /// When `id` is not a plugin id: a test's mistake.
    #[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
    pub fn fake(id: &str, name: &str, description: &str, source_name: &str) -> Self {
        use super::names::PluginId;
        use super::remote::RemoteCard;
        use super::sources::SourceId;
        let (id, source) = (
            PluginId::parse(id).unwrap(),
            SourceId::parse("catalogue-test").unwrap(),
        );
        Self {
            plugin: RemotePlugin {
                id,
                card: RemoteCard {
                    name: Some(name.to_owned()),
                    description: Some(description.to_owned()),
                    ..RemoteCard::default()
                },
                version: "1.0.0".into(),
                published: None,
                security: false,
                papote: None,
                compatible: true,
                source,
                offers: Vec::new(),
                has_logo: false,
                stale: false,
                local_copy: false,
                installed: None,
            },
            source_name: source_name.to_owned(),
        }
    }
}

#[cfg(any(test, feature = "fakes"))]
#[async_trait]
impl PluginOffers for FixedOffers {
    async fn offered(&self) -> Result<Vec<OfferedPlugin>, String> {
        self.0.clone()
    }
}
