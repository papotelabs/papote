//! `link.resolve` through the gateway: the links a view or a conversation wrote, resolved by the
//! owners of their schemes among the plugins added to the workspace. A child of [`super`].

use super::{GatewayError, PluginGateway};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::PluginError;
use crate::plugin::links::{LinkResult, MAX_LINKS, resolve};
use crate::plugin::names::PluginId;

impl PluginGateway {
    /// `link.resolve`: one result per link, in order, through the owners of their schemes
    /// among the plugins added to `workspace` ([`super::links`]). More than
    /// [`super::links::MAX_LINKS`] is refused; the shell splits.
    pub async fn resolve_links(
        &self,
        workspace: &WorkspaceSlug,
        links: Vec<String>,
    ) -> Result<Vec<LinkResult>, GatewayError> {
        self.resolve_links_of(workspace, links, None).await
    }

    /// [`PluginGateway::resolve_links`] for the links `conversation` wrote: when it works in a
    /// folder of its own in `workspace`, each owner is given it as `base` (relative to the
    /// workspace folder), so a link opens the file of that folder. An unknown conversation or
    /// one of another workspace has no `base`.
    pub async fn resolve_links_of(
        &self,
        workspace: &WorkspaceSlug,
        links: Vec<String>,
        conversation: Option<&ConversationId>,
    ) -> Result<Vec<LinkResult>, GatewayError> {
        if links.len() > MAX_LINKS {
            return Err(PluginError::Invalid(format!(
                "{} links: at most {MAX_LINKS} a call",
                links.len()
            ))
            .into());
        }
        self.check(workspace).await?;
        // A plugin held back (given to another copy) resolves no link.
        let added: Vec<PluginId> = (self.added_in_force(workspace).await?.into_iter())
            .map(|g| g.plugin)
            .collect();
        let found = self.host.found();
        let base = match conversation {
            Some(id) => self
                .store
                .conversation(id)
                .await?
                .filter(|c| c.workspace.as_ref() == Some(workspace))
                .and_then(|c| c.working_folder.map(|f| f.path)),
            None => None,
        };
        Ok(resolve(
            self.host.as_ref(),
            workspace,
            &added,
            &found,
            links,
            base.as_deref(),
        )
        .await)
    }
}
