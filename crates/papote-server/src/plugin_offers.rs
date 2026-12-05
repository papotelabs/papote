//! The engine's [`PluginOffers`] port: what the enabled sources offer, for the agent's
//! `papote.search_plugins`, read as `plugin.remoteList` reads it
//! ([`crate::remote_read::remote_plugins`]), so the agent finds what the Marketplace lists:
//! the built-in catalogue, the Papote catalogue and the person's own sources, under
//! `remoteMarketplace` the same way.

use crate::experimental::Experimental;
use crate::installed_methods::InstalledPlugins;
use crate::remote_read::remote_plugins;
use crate::sources_methods::PluginSources;
use async_trait::async_trait;
use papote_core::plugin::offers::{OfferedPlugin, PluginOffers};
use std::sync::Arc;

/// The sources and `installed.json` of the server, read at each search.
pub(crate) struct SourceOffers {
    /// The saved sources; `None` without an app data folder: nothing is offered.
    pub sources: Option<PluginSources>,
    /// `installed.json`, which decides which source a plugin's card is from.
    pub installed: Option<InstalledPlugins>,
    /// `remoteMarketplace`, read at each search.
    pub experimental: Arc<Experimental>,
}

#[async_trait]
impl PluginOffers for SourceOffers {
    async fn offered(&self) -> Result<Vec<OfferedPlugin>, String> {
        let on = self.experimental.now().remote_marketplace;
        let (plugins, names) = remote_plugins(self.sources.as_ref(), self.installed.as_ref(), on)
            .await
            .map_err(|e| e.message)?;
        Ok(plugins
            .into_iter()
            .map(|plugin| OfferedPlugin {
                // Every source listed is named; its id is the fallback all the same.
                source_name: names
                    .get(&plugin.source)
                    .cloned()
                    .unwrap_or_else(|| plugin.source.to_string()),
                plugin,
            })
            .collect())
    }
}
