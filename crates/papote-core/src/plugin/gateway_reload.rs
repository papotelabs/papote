//! The gateway's side of **Reload** ([`super::super::reload`]): a plugin's manifest read again
//! from its folder and put in force everywhere it is added, and the new permissions it asks for
//! granted only once the person confirms them, workspace by workspace. Also which workspaces
//! a plugin is added to ([`PluginGateway::added_in`]), which a removal from disk checks.

use super::super::added::PluginRef;
use super::super::manifest::Manifest;
use super::super::names::PluginId;
use super::super::refusal::ChangeRefusal;
use super::super::reload::{PluginReload, UngrantedPermissions, grant_more, is_empty, ungranted};
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::permission_items::legacy::items_of;
use crate::permission_items::{Item, RiskSizes};
use crate::plugin::PluginError;
use crate::plugin::permissions::Permissions;
use crate::plugin::request_view::{RequestView, requests_of};

impl PluginGateway {
    /// **Reload**: reads `plugin`'s manifest again from its folder (an id, or a refused folder's
    /// `folder:<name>` key) and puts it in force in every workspace it is added to, its running
    /// processes restarted from a new dev copy. Instance-wide: the plugins found are the
    /// server's, not a workspace's.
    ///
    /// No permission changes: the answer lists, per workspace, what the manifest asks for now
    /// beyond the grant there ([`PluginReload::ungranted`]); the plugin runs under its grant as
    /// recorded until [`PluginGateway::grant_new`]. The digest of its backend files as they
    /// are now is recorded ([`PluginGateway::record_new_files`]): a Reload is how the person
    /// accepts files changed on disk. A manifest that no longer reads, or names another id, is
    /// refused ([`PluginError::Invalid`]) and the plugin stays as it was.
    pub async fn reload(&self, plugin: &str) -> Result<PluginReload, GatewayError> {
        let id = self.host.reread(plugin).await?;
        let found = self.host.found();
        let manifest = found.get(id.as_str()).ok_or_else(|| {
            PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {id}"))
        })?;
        // Reread already: put in force before a store error is answered.
        let recorded = self.record_new_files(&id, manifest).await;
        let ungranted = self.ungranted_everywhere(&id, manifest).await;
        self.host.reloaded(&id);
        recorded?;
        Ok(PluginReload {
            plugin: id.clone(),
            version: manifest.version.clone(),
            ungranted: ungranted?,
        })
    }

    /// Per workspace `id` is added to, in the order of the workspaces, what `manifest` asks
    /// for beyond the grant there; the workspaces whose grant covers it are left out.
    pub(super) async fn ungranted_everywhere(
        &self,
        id: &PluginId,
        manifest: &Manifest,
    ) -> Result<Vec<UngrantedPermissions>, GatewayError> {
        let mut out = Vec::new();
        for workspace in self.store.workspaces().await? {
            let added = self.store.added_plugins(&workspace.slug).await?;
            let Some(grant) = added.iter().find(|g| g.plugin == *id) else {
                continue;
            };
            let new = ungranted(&grant.unblocked(&manifest.permissions), &grant.permissions);
            if !is_empty(&new) {
                let requests = new_requests(manifest, &new);
                out.push(UngrantedPermissions {
                    workspace: workspace.slug,
                    permissions: new,
                    requests,
                });
            }
        }
        Ok(out)
    }

    /// The person confirmed, in `workspace`, what a reload said `plugin`'s manifest asks for
    /// beyond its grant there: `shown`, exactly as [`PluginReload::ungranted`] gave it. Unless
    /// that is still exactly what is new, nothing is granted and the call is refused with
    /// [`ChangeRefusal::Changed`] (reload and ask again), so one confirmation never grants more
    /// than the person saw. The grant then also records the manifest's version, its component's
    /// hash now and where its programs are found; a running runner gets the grant at once, and
    /// a plugin starting or running is restarted so new file roots apply (one not running
    /// starts with them, and is not started by this).
    ///
    /// `declined` are the new items the person left unticked on the update card: they are not
    /// granted and stay not listed. Each must be one of the new items, else the call is refused
    /// ([`PluginError::Invalid`]) and nothing is granted.
    pub async fn grant_new(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        shown: &Permissions,
        declined: &[String],
    ) -> Result<(), GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let found = self.host.found();
        let manifest = found.get(plugin).ok_or_else(|| {
            PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}"))
        })?;
        let grant = super::grant::grant_in(&mut added, workspace, plugin)?;
        let new = ungranted(&grant.unblocked(&manifest.permissions), &grant.permissions);
        if new != *shown {
            return Err(ChangeRefusal::Changed(PluginRef::of(&found, plugin)).into());
        }
        let mut next = grant.permissions.clone();
        grant_more(&mut next, &new);
        next.validate()
            .map_err(|e| PluginError::Invalid(format!("cannot grant it: {e}")))?;
        grant.replace_permissions(next);
        let new_items = items_of(plugin, &new);
        for text in declined {
            let item = Item::parse(text)
                .map_err(|e| PluginError::Invalid(format!("declined {text}: {e}")))?;
            if !new_items.contains(&item) || !grant.remove_granted(&item) {
                return Err(PluginError::Invalid(format!(
                    "{text} is not one of the new items: it cannot be left unticked"
                ))
                .into());
            }
        }
        grant.version = manifest.version.clone();
        self.record_programs(grant).await;
        self.record_component(manifest, grant, None).await?;
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.restart_if_running(workspace, plugin).await;
        Ok(())
    }
}

/// The items of `new` (what a reload asks for beyond a grant), as the manifest requested them:
/// its words, size and reason, in the order the manifest lists them.
fn new_requests(manifest: &Manifest, new: &Permissions) -> Vec<RequestView> {
    let wanted = items_of(manifest.id.as_str(), new);
    let sizes = RiskSizes::shipped();
    requests_of(manifest, &sizes)
        .into_iter()
        .filter(|r| {
            Item::parse(&r.item)
                .map(|item| wanted.contains(&item))
                .unwrap_or(false)
        })
        .collect()
}

impl PluginGateway {
    /// The workspaces `plugin` is added to, in the order of the workspaces: removing an
    /// installed plugin from disk is refused while there are some
    /// ([`crate::plugin::install_plan::check_uninstall`]). By id: a local plugin shadowing an
    /// installed one is the same plugin to the workspaces. Read under
    /// [`PluginGateway::hold_for_uninstall`], so no add changes it before the removal.
    pub(super) async fn added_in(&self, plugin: &str) -> Result<Vec<WorkspaceSlug>, GatewayError> {
        let mut out = Vec::new();
        for workspace in self.store.workspaces().await? {
            let added = self.store.added_plugins(&workspace.slug).await?;
            if added.iter().any(|g| g.plugin.as_str() == plugin) {
                out.push(workspace.slug);
            }
        }
        Ok(out)
    }
}
