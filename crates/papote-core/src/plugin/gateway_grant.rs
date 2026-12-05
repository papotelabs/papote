//! The gateway's changes of one plugin's grant in a workspace, after it was added: **Always
//! allow** and **Allow once** of a `permission-refused` card ([`super::super::refused`]), and
//! `plugin.revoke` of the plugin settings page ([`super::super::revoke`]).

use super::super::activity::Activity;
use super::super::grant_log;
use super::super::live_grant::Allowances;
use super::super::names::{GrantOwner, PluginId};
use super::super::refusal::{ChangeRefusal, PluginRef};
use super::super::refused::Addition;
use super::super::revoke::{RevokeFault, granted_program_names, revoke};
use super::super::view::PluginState;
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::plugin::PluginError;
use crate::plugin::added::PluginGrant;
use crate::plugin::permissions::Permissions;
use std::path::PathBuf;

/// `plugin`'s grant in `added`, or [`NotFoundReason::NotAdded`].
fn grant_in<'a>(
    added: &'a mut [PluginGrant],
    workspace: &WorkspaceSlug,
    plugin: &str,
) -> Result<&'a mut PluginGrant, PluginError> {
    added
        .iter_mut()
        .find(|g| g.plugin.as_str() == plugin)
        .ok_or_else(|| {
            PluginError::not_found(
                NotFoundReason::NotAdded,
                format!("plugin {plugin} is not added to workspace {workspace}"),
            )
        })
}

impl PluginGateway {
    /// **Always allow** on a first-use gate card: records the bare `tool` in the plugin's grant
    /// in `workspace` ([`PluginGrant::allowed_tools`]), so a call of it no longer asks there.
    /// A tool its manifest marks in `confirm` asks on every call all the same.
    pub async fn allow_tool(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        tool: &str,
    ) -> Result<(), GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = grant_in(&mut added, workspace, plugin)?;
        if !grant.allowed_tools.insert(tool.to_owned()) {
            return Ok(());
        }
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        Ok(())
    }

    /// **Always allow** on a `permission-refused` card: adds `addition` to the plugin's grant
    /// in `workspace` (the manifest is unchanged), with where a program is found now, and
    /// tells the host, which sends a running runner its new network, programs and secrets at
    /// once; a file root applies at the plugin's next start. Returns the grant as recorded now.
    pub async fn allow_always(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        addition: &Addition,
    ) -> Result<PluginGrant, GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = grant_in(&mut added, workspace, plugin)?;
        addition
            .add_to(&mut grant.permissions)
            .map_err(|e| PluginError::Unavailable(format!("cannot grant it: {e}")))?;
        if let Addition::Program(name) = addition
            && !grant.program_paths.contains_key(name)
        {
            self.record_program(grant, name).await;
        }
        let grant = grant.clone();
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.log_grant(&[grant_log::allowed(
            workspace,
            &GrantOwner::from(&grant.plugin),
            addition,
        )]);
        Ok(grant)
    }

    /// Writes grant-change entries to Activity, when the gateway was given a sink for them.
    /// Called once the change is recorded, never before: a refused change leaves no entry.
    pub fn log_grant(&self, entries: &[Activity]) {
        if let Some(sink) = &self.activity {
            for entry in entries {
                sink.plugin_activity(entry.clone());
            }
        }
    }

    /// `plugin.revoke`: takes `entries` out of the plugin's grant in `workspace`, all of them or
    /// none ([`revoke`]): one no longer in the grant refuses the call with
    /// [`ChangeRefusal::GrantChanged`] (read the grant again and ask the person again), naming
    /// none is [`PluginError::Invalid`]. The recorded path and check of a program no longer granted are
    /// forgotten, so an **Always allow** of it later finds it anew.
    ///
    /// The host is told, which publishes the plugin's entry with the reduced grant and sends a
    /// running runner its reduced network, programs and secrets at once (`grant.update`); host
    /// capabilities are read by the shell and the app from that entry. A file root is fixed
    /// when the component is instantiated, so when one is revoked and the plugin is starting or
    /// running there, it is restarted at once (a call under way ends with it); a plugin not
    /// running starts with the reduced grant anyway. Returns whether it was restarted. What
    /// **Allow once** lends for a running turn is not touched: it ends with the turn.
    pub async fn revoke(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        entries: &Permissions,
    ) -> Result<bool, GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = grant_in(&mut added, workspace, plugin)?;
        let (permissions, revoked) =
            revoke(&grant.permissions, entries).map_err(|fault| match fault {
                RevokeFault::Empty => GatewayError::from(PluginError::Invalid(fault.to_string())),
                RevokeFault::NotGranted(_) => {
                    ChangeRefusal::GrantChanged(PluginRef::of(&self.host.found(), plugin)).into()
                }
            })?;
        grant.permissions = permissions;
        let owner = GrantOwner::from(&grant.plugin);
        let names = granted_program_names(&grant.permissions);
        grant.program_paths.retain(|name, _| names.contains(name));
        grant.program_checks.retain(|c| names.contains(&c.name));
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.log_grant(&grant_log::revoked(workspace, &owner, entries));
        let running = self
            .host
            .snapshot(workspace)
            .get(plugin)
            .is_some_and(|v| matches!(v.state, PluginState::Starting | PluginState::Running));
        if !(revoked.files && running) {
            return Ok(false);
        }
        // A start failure shows on the topic; the grant is recorded either way.
        Ok(self.host.restart(workspace, plugin).await.is_ok())
    }

    /// Where `name` is found now, for an **Allow once** of a program.
    pub async fn locate_program(&self, name: &str) -> Option<PathBuf> {
        let mut found = self.host.locate_programs(&[name.to_owned()]).await;
        found.remove(name)
    }

    /// Lends `plugin` in `workspace` what **Allow once** allowed, for the turns still running.
    pub fn set_allowed_once(&self, workspace: &WorkspaceSlug, plugin: &PluginId, lent: Allowances) {
        self.host.set_allowed_once(workspace, plugin, lent);
    }
}
