//! `papote.search_plugins` in the loop: the plugins found and what the enabled sources offer,
//! read now, searched ([`crate::search_plugins`]). Offered wherever `papote.propose_plugin` is,
//! since its results are what that tool takes.

use super::Engine;
use super::tools::ToolStep;
use crate::plugin::added::PluginGrant;
use crate::plugin::offers::PluginOffers;
use crate::search_plugins::{SearchInput, parse_search, render, search};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

impl Engine {
    /// Where `papote.search_plugins` reads what the enabled sources offer; by default
    /// [`crate::plugin::offers::NoPluginOffers`], so only the installed plugins are listed.
    pub fn with_plugin_offers(mut self, offers: Arc<dyn PluginOffers>) -> Self {
        self.offers = offers;
        self
    }

    /// `papote.search_plugins` in a workspace whose added plugins are `added`. A source listing
    /// that cannot be read is said in the result, which still lists the installed plugins.
    pub(super) async fn search_plugins_tool(
        &self,
        input: &Value,
        added: &[PluginGrant],
    ) -> ToolStep {
        let args = match parse_search(input) {
            Ok(args) => args,
            Err(e) => return ToolStep::error(e),
        };
        let (offered, unread) = match self.offers.offered().await {
            Ok(offered) => (offered, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let found = self.ports.plugins.found();
        let added: BTreeSet<String> = added.iter().map(|g| g.plugin.to_string()).collect();
        let hits = search(
            &SearchInput {
                found: &found,
                offered: &offered,
                added: &added,
                experimental_plugins: self.experimental_plugins(),
            },
            args.query.as_deref(),
        );
        match render(&hits, unread.as_deref()) {
            Ok(text) => ToolStep::ok(text),
            Err(e) => ToolStep::error(e),
        }
    }
}
