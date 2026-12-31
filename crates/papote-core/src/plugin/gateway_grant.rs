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
use crate::permission_items::{Item, Kind};
use crate::plugin::PluginError;
use crate::plugin::added::PluginGrant;
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::in_force::InForce;
use crate::plugin::permissions::{Permissions, ProgramRequirement};
use crate::plugin::permissions_view::{self, ItemsChange};
use std::path::PathBuf;

/// `plugin`'s grant in `added`, or [`NotFoundReason::NotAdded`].
pub(super) fn grant_in<'a>(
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
    /// [`grant_in`], refused when the grant is held back: its copy is not the one found now
    /// ([`InForce::check_in_force`]). What gives a plugin more (a permission, an account, an
    /// allowed tool, a program) goes through it; listing, narrowing and removing do not.
    pub(super) fn grant_to_widen<'a>(
        &self,
        added: &'a mut [PluginGrant],
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<&'a mut PluginGrant, PluginError> {
        let grant = grant_in(added, workspace, plugin)?;
        self.host.check_in_force(grant)?;
        Ok(grant)
    }
}

/// Forgets the recorded path and check of every program `grant` no longer grants, so an
/// **Always allow** of it later finds it anew.
fn forget_ungranted_programs(grant: &mut PluginGrant) {
    let names = granted_program_names(&grant.permissions);
    grant.program_paths.retain(|name, _| names.contains(name));
    grant.program_checks.retain(|c| names.contains(&c.name));
}

/// `item` is not in the list the change takes it from.
fn not_listed(item: &Item, list: &str) -> GatewayError {
    PluginError::Invalid(format!("{item} is not in the {list} list: read it again")).into()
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
        let grant = self.grant_to_widen(&mut added, workspace, plugin)?;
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
        let grant = self.grant_to_widen(&mut added, workspace, plugin)?;
        let mut next = grant.permissions.clone();
        addition
            .add_to(&mut next)
            .map_err(|e| PluginError::Invalid(format!("cannot grant it: {e}")))?;
        grant.replace_permissions(next);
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

    /// Adds `item` (a value or a glob) to the plugin's Granted list in `workspace`, as the
    /// agent's approval level or the person allowed it (step ③): with where a program is
    /// found now, and the host told, which sends a running runner its widened grant at once.
    /// A file root applies at the plugin's next start. Returns whether the list changed.
    pub async fn allow_item(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        item: &Item,
        origin: GrantOrigin,
    ) -> Result<bool, GatewayError> {
        if item.kind() == Kind::Account {
            return Err(PluginError::Invalid(format!(
                "{item}: an account is granted with its scopes, through allow_account"
            ))
            .into());
        }
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = self.grant_to_widen(&mut added, workspace, plugin)?;
        let before = grant.clone();
        let changed = grant.grant_item_by(item.clone(), origin);
        if item.kind() == Kind::Program
            && !item.is_glob()
            && !grant.program_paths.contains_key(item.target())
        {
            self.record_program(grant, item.target()).await;
        }
        if *grant == before {
            // Already granted, with its program found: nothing to write or republish.
            return Ok(false);
        }
        let owner = GrantOwner::from(&grant.plugin);
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        if changed {
            self.log_grant(&[grant_log::item_granted(workspace, &owner, item)]);
        }
        Ok(changed)
    }

    /// Adds `item` to the plugin's Blocked list in `workspace` (**Never**): what it covers is
    /// refused at once, with no card, until the person unblocks it. Returns whether the list
    /// changed.
    pub async fn block_item(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        item: &Item,
    ) -> Result<bool, GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = grant_in(&mut added, workspace, plugin)?;
        let changed = grant.block_item(item.clone());
        let owner = GrantOwner::from(&grant.plugin);
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        if changed {
            self.log_grant(&[grant_log::item_blocked(workspace, &owner, item)]);
        }
        Ok(changed)
    }

    /// The plugin's grant in `workspace` as recorded now, for its page's "What it may touch".
    pub async fn grant_of(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<PluginGrant, GatewayError> {
        self.check(workspace).await?;
        let mut added = self.store.added_plugins(workspace).await?;
        Ok(grant_in(&mut added, workspace, plugin)?.clone())
    }

    /// `grant`'s lists as its page shows them, with what its manifest asks for and it lacks.
    pub fn permissions_view(
        &self,
        grant: &PluginGrant,
        sizes: &crate::permission_items::RiskSizes,
    ) -> permissions_view::PermissionsView {
        let found = self.host.found();
        let requests = found.get(grant.plugin.as_str()).map(|m| &m.requests[..]);
        permissions_view::of_grant_with(grant, requests, sizes)
    }

    /// A change of the plugin's lists from its page: the items of `change.remove` leave Granted
    /// (and are dismissed: no update or start asks for them again, [`PluginGrant::dismiss`]),
    /// those of `change.block` join Blocked (and leave Granted), those of `change.unblock` leave
    /// Blocked, and those of `change.grant` (**Grant again**: only what the manifest asks for
    /// and the grant lacks, never a blocked item) join Granted, a program with where it is found
    /// now. All of it applies or none: an item that is not where it should be is
    /// [`PluginError::Invalid`], and an item that is not one, too. The recorded path of a
    /// program no longer granted is forgotten. The host is told, which sends a running runner its
    /// reduced grant at once; a file root is fixed when the plugin starts, so when one leaves
    /// Granted and the plugin is starting or running there, it is restarted. Returns the grant as
    /// recorded now, and whether the plugin was restarted.
    pub async fn change_items(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        change: &ItemsChange,
    ) -> Result<(PluginGrant, bool), GatewayError> {
        let parse = |texts: &[String]| -> Result<Vec<Item>, GatewayError> {
            texts
                .iter()
                .map(|t| {
                    Item::parse(t).map_err(|e| PluginError::Invalid(format!("{t}: {e}")).into())
                })
                .collect()
        };
        let (remove, block, unblock, regrant) = (
            parse(&change.remove)?,
            parse(&change.block)?,
            parse(&change.unblock)?,
            parse(&change.grant)?,
        );
        if remove.is_empty() && block.is_empty() && unblock.is_empty() && regrant.is_empty() {
            return Err(PluginError::Invalid("name at least one item to change".into()).into());
        }
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = if unblock.is_empty() && regrant.is_empty() {
            grant_in(&mut added, workspace, plugin)?
        } else {
            self.grant_to_widen(&mut added, workspace, plugin)?
        };
        let owner = GrantOwner::from(&grant.plugin);
        let mut entries = Vec::new();
        let mut files_left = false;
        let mut files_back = false;
        for item in &remove {
            if !grant.remove_granted(item) {
                return Err(not_listed(item, "granted"));
            }
            files_left |= item.kind().is_files();
            entries.push(grant_log::item_removed(workspace, &owner, item));
        }
        // The person's no: an update or a start does not ask for it again.
        grant.dismiss(remove.iter().cloned());
        for item in &block {
            if grant.remove_granted(item) {
                files_left |= item.kind().is_files();
                entries.push(grant_log::item_removed(workspace, &owner, item));
            }
            if grant.block_item(item.clone()) {
                entries.push(grant_log::item_blocked(workspace, &owner, item));
            }
        }
        for item in &unblock {
            if !grant.unblock(item) {
                return Err(not_listed(item, "blocked"));
            }
            entries.push(grant_log::item_unblocked(workspace, &owner, item));
        }
        if !regrant.is_empty() {
            // Only what the manifest asks for, and not what the person blocked.
            let found = self.host.found();
            let manifest = found.get(plugin);
            let asked = manifest
                .map(|m| permissions_view::regrantable(grant, &m.requests))
                .unwrap_or_default();
            for item in &regrant {
                let Some((request, manifest)) =
                    asked.iter().find(|r| &r.item == item).zip(manifest)
                else {
                    return Err(PluginError::Invalid(format!(
                        "{item} is not something the plugin's manifest asks for and the grant lacks: read the lists again"
                    ))
                    .into());
                };
                files_back |= item.kind().is_files();
                // Rebuilt from the manifest's declaration, so what a **Remove** took out with
                // it (a program's version constraint and homes) comes back.
                if grant.grant_item_declared(item.clone(), &manifest.permissions) {
                    entries.push(grant_log::item_granted(workspace, &owner, item));
                }
                if item.kind() == Kind::Program && !item.is_glob() {
                    let requirement = ProgramRequirement {
                        name: item.target().to_owned(),
                        constraint: request.version.clone(),
                    };
                    self.record_requirement(grant, requirement).await;
                }
            }
        }
        forget_ungranted_programs(grant);
        let after = grant.clone();
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.log_grant(&entries);
        let restarted =
            (files_left || files_back) && self.restart_if_running(workspace, plugin).await;
        Ok((after, restarted))
    }

    /// Writes grant-change entries to Activity, when the gateway was given a sink for them.
    /// Called once the change is recorded, never before: a refused change leaves no entry.
    pub fn log_grant(&self, entries: &[Activity]) {
        if let Some(sink) = &self.activity {
            for entry in entries {
                sink.plugin_activity(entry.clone());
            }
        }
        self.tell_account_grants(entries);
    }

    /// `plugin.revoke`: takes `entries` out of the plugin's grant in `workspace`, all of them or
    /// none ([`revoke`]), each then dismissed ([`PluginGrant::dismiss`]: no update or start
    /// asks for it again): one no longer in the grant refuses the call with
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
        grant.replace_permissions(permissions);
        // The person's no: an update or a start does not ask for it again.
        grant.dismiss(crate::permission_items::legacy::items_of(plugin, entries));
        let owner = GrantOwner::from(&grant.plugin);
        forget_ungranted_programs(grant);
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.log_grant(&grant_log::revoked(workspace, &owner, entries));
        Ok(revoked.files && self.restart_if_running(workspace, plugin).await)
    }

    /// Restarts `plugin` in `workspace` when it is starting or running there, so a grant
    /// change fixed at instantiation (a file root) applies at once; a plugin not running starts
    /// with the new grant anyway and is left alone. Returns whether it was restarted: a start
    /// failure shows on the topic, and the grant is recorded either way.
    pub async fn restart_if_running(&self, workspace: &WorkspaceSlug, plugin: &str) -> bool {
        let running = self
            .host
            .snapshot(workspace)
            .get(plugin)
            .is_some_and(|v| matches!(v.state, PluginState::Starting | PluginState::Running));
        running && self.host.restart(workspace, plugin).await.is_ok()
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
