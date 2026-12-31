//! What added plugins' manifests ask for beyond their grants, outside a Reload or an update.
//!
//! The server reads the plugins found at each start, as they are on disk: a plugin whose
//! `plugin.json` changed while Papote was closed (the dev loop's `plugins/`, a local folder
//! rebuilt) runs under its grant as recorded, short of what the new manifest asks for, and
//! nothing asked the person. [`PluginGateway::new_asks`] answers it from the current state, in
//! the shape of a Reload's answer, so a window that connects asks the person with the same
//! card and grants it with [`PluginGateway::grant_new`]; [`PluginGateway::dismiss_new`]
//! records what the person closed the card on, so it is not asked again. Nothing here grants.

use super::super::new_asks::asked_beyond;
use super::super::reload::{PluginReload, UngrantedPermissions, is_empty};
use super::grant::grant_in;
use super::reload::new_requests;
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::permission_items::legacy::items_of;
use crate::plugin::PluginError;
use crate::plugin::permissions::Permissions;

impl PluginGateway {
    /// Per plugin added somewhere, what its manifest as found now asks for beyond its grant in
    /// each workspace ([`asked_beyond`]: nothing a grant covers, nothing blocked, nothing the
    /// person dismissed), as [`PluginGateway::reload`] answers it: plugins in the order the
    /// workspaces and their added lists give them first, each with its workspaces in order.
    /// Only plugins with something to ask are listed. `workspace` narrows it to one (an
    /// unknown one is [`NotFoundReason::UnknownWorkspace`]).
    ///
    /// A grant held back, or given to another kind of backend, is left out (the plugins topic
    /// shows it failed, saying why): nothing is granted there, so `held_back` is always empty.
    /// Read only: called by every window that connects, it starts and changes nothing.
    pub async fn new_asks(
        &self,
        workspace: Option<&WorkspaceSlug>,
    ) -> Result<Vec<PluginReload>, GatewayError> {
        if let Some(slug) = workspace {
            self.check(slug).await?;
        }
        let found = self.host.found();
        let mut out: Vec<PluginReload> = Vec::new();
        for ws in self.store.workspaces().await? {
            if workspace.is_some_and(|w| *w != ws.slug) {
                continue;
            }
            for grant in self.store.added_plugins(&ws.slug).await? {
                let Some(manifest) = found.get(grant.plugin.as_str()) else {
                    continue;
                };
                if self.not_running_as_read(&grant, manifest).is_some() {
                    continue;
                }
                let new = asked_beyond(&grant, &manifest.permissions);
                if is_empty(&new) {
                    continue;
                }
                let entry = UngrantedPermissions {
                    workspace: ws.slug.clone(),
                    requests: new_requests(manifest, &new),
                    permissions: new,
                };
                match out.iter_mut().find(|r| r.plugin == grant.plugin) {
                    Some(r) => r.ungranted.push(entry),
                    None => out.push(PluginReload {
                        plugin: grant.plugin.clone(),
                        version: manifest.version.clone(),
                        ungranted: vec![entry],
                        held_back: Vec::new(),
                    }),
                }
            }
        }
        Ok(out)
    }

    /// The person closed, in `workspace`, the card that asked for `shown` (what
    /// [`PluginGateway::new_asks`], a Reload or an update said `plugin`'s manifest asks for
    /// there) without granting it: each of its items still new is recorded as dismissed
    /// ([`crate::plugin::added::PluginGrant::dismiss`]), and no longer asked, until the
    /// manifest asks for something else. One no longer new (granted, blocked or dismissed
    /// since) is passed over. Grants and blocks nothing, so a held-back grant may be answered
    /// too; the plugin is not restarted.
    pub async fn dismiss_new(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        shown: &Permissions,
    ) -> Result<(), GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let found = self.host.found();
        let manifest = found.get(plugin).ok_or_else(|| {
            PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}"))
        })?;
        let grant = grant_in(&mut added, workspace, plugin)?;
        let new = items_of(plugin, &asked_beyond(grant, &manifest.permissions));
        let still_new = items_of(plugin, shown)
            .into_iter()
            .filter(|i| new.contains(i));
        if !grant.dismiss(still_new) {
            return Ok(());
        }
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        Ok(())
    }
}
