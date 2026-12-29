//! The gateway's side of a plugin view watching a browser page's frames (Browser plugin,
//! piece 9): the facts [`may_watch`] judges, read from the grant, the manifest and the store.

use super::super::browser::PageOwner;
use super::super::browser::screencast::{WatchFacts, WatchRefusal, may_watch};
use super::super::host::HostCapability;
use super::super::view_ref::ViewRef;
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;

impl PluginGateway {
    /// Whether `view` of `plugin` in `workspace` may watch `page`'s frames (Browser plugin,
    /// piece 9): [`may_watch`]'s rules on the grant as recorded, the manifest as found and the
    /// conversation as stored now. `Ok(Err(_))` is the refusal; `Err` a missing workspace or a
    /// store that failed.
    pub async fn may_watch_page(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        view: &ViewRef,
        page: &PageOwner,
    ) -> Result<Result<(), WatchRefusal>, GatewayError> {
        self.check(workspace).await?;
        // A plugin held back (given to another copy) watches no page.
        let grant = (self.added_in_force(workspace).await?.into_iter())
            .find(|g| g.plugin.as_str() == plugin);
        let acts_for_person = match self.host.found().get(plugin) {
            Some(manifest) => manifest.contribute.acts_for_person(view),
            None => Err(format!("plugin {plugin} is not found")),
        };
        let conversation = match page {
            PageOwner::Person | PageOwner::Tab(_) => None,
            PageOwner::Conversation(id) => self.store.conversation(id).await?.map(|c| c.workspace),
        };
        let facts = WatchFacts {
            added: grant.is_some(),
            // Only a view acting for the person is ever drawn a page, so both are needed.
            granted: grant.is_some_and(|g| {
                let host = &g.permissions.host;
                host.contains(&HostCapability::Browser)
                    && host.contains(&HostCapability::BrowserPerson)
            }),
            acts_for_person,
            conversation,
        };
        Ok(may_watch(workspace, plugin, view, page, &facts))
    }
}
