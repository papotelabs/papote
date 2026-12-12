//! Who may change plugins now. A change of one workspace's plugins (an add, a removal, a
//! grant, a deletion of the workspace) holds that workspace; an uninstall holds them all, so
//! no `plugin.add` slips in between "no workspace has it added" and its removal from disk.
//! Neither waits: a hold that cannot be taken is [`GatewayError::Busy`], to try again.

use super::super::names::PluginId;
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};

/// The changes under way.
#[derive(Default)]
pub(super) struct Changes {
    /// Workspaces whose plugins are being changed.
    workspaces: BTreeSet<WorkspaceSlug>,
    /// Every workspace is held, those created meanwhile included ([`PluginGateway::hold_all`]).
    all: bool,
}

/// Shared by the gateway's clones.
pub(super) type Changing = Arc<Mutex<Changes>>;

fn lock(changing: &Changing) -> MutexGuard<'_, Changes> {
    changing.lock().unwrap_or_else(|p| p.into_inner())
}

/// Holds a workspace's plugins for one change; released on drop.
pub(super) struct Hold {
    changing: Changing,
    slug: WorkspaceSlug,
}

impl Drop for Hold {
    fn drop(&mut self) {
        lock(&self.changing).workspaces.remove(&self.slug);
    }
}

/// Holds every workspace's plugins; released on drop.
struct HoldAll {
    changing: Changing,
}

impl Drop for HoldAll {
    fn drop(&mut self) {
        lock(&self.changing).all = false;
    }
}

/// The hold of an uninstall ([`PluginGateway::hold_for_uninstall`]): no workspace's plugins
/// change while it lives.
pub struct UninstallHold {
    _all: HoldAll,
    /// The workspaces that have the plugin added, read under the hold: the uninstall is
    /// refused unless it is empty.
    pub added_in: Vec<WorkspaceSlug>,
}

impl PluginGateway {
    /// Takes the workspace's plugins for one change, or [`GatewayError::Busy`].
    pub(super) fn hold(&self, workspace: &WorkspaceSlug) -> Result<Hold, GatewayError> {
        let mut changes = lock(&self.changing);
        if changes.all || !changes.workspaces.insert(workspace.clone()) {
            return Err(GatewayError::Busy);
        }
        Ok(Hold {
            changing: self.changing.clone(),
            slug: workspace.clone(),
        })
    }

    /// Takes every workspace's plugins, or [`GatewayError::Busy`] while any is being changed.
    fn hold_all(&self) -> Result<HoldAll, GatewayError> {
        let mut changes = lock(&self.changing);
        if changes.all || !changes.workspaces.is_empty() {
            return Err(GatewayError::Busy);
        }
        changes.all = true;
        Ok(HoldAll {
            changing: self.changing.clone(),
        })
    }

    /// Holds the workspace's plugins while it is deleted (`workspace.delete`), so no add or
    /// remove runs meanwhile and writes rows for a workspace that is going; released on drop.
    /// [`GatewayError::Busy`] while another change of its plugins is under way.
    pub(crate) fn hold_for_deletion(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<impl Sized + use<>, GatewayError> {
        self.hold(workspace)
    }

    /// Holds every workspace's plugins, then reads which have `plugin` added. Keep the hold
    /// until the plugin is removed from disk and the removal is put in force
    /// ([`PluginGateway::installed_changed`]): until then no `plugin.add` can grant it.
    /// [`GatewayError::Busy`] while a change of some workspace's plugins is under way.
    pub async fn hold_for_uninstall(
        &self,
        plugin: &PluginId,
    ) -> Result<UninstallHold, GatewayError> {
        let all = self.hold_all()?;
        let added_in = self.added_in(plugin.as_str()).await?;
        Ok(UninstallHold {
            _all: all,
            added_in,
        })
    }
}
