//! The plugin gateway: the one way the server reaches plugins for the shell (a view's `call`,
//! a status refresh, a view's source, a restart, the `workspace/<slug>/plugins` snapshot), and
//! the way plugins are added to and removed from a workspace.
//!
//! It stands between the server and the [`PluginHost`] port so that every call from the shell
//! passes one place, where the permission checks and the Activity log will go
//! (wiki: Backend design, Plugin API call). Today it checks that the workspace exists; the
//! host refuses calls to a plugin not added there.
//!
//! Adding and removing follow the rules of [`super::added`]: the records are written to the
//! store first, then the host is told, so a crash between the two is mended by
//! [`PluginGateway::load`] at the next start.

use super::added::{AddPlan, ChangeError, ChangeRefusal, PluginGrant, PluginRef, check_remove};
use super::details::PluginDetails;
use super::granted_roots::GrantedRoot;
use super::host::HostCapability;
use super::in_force::InForce;
use super::manifest::{BackendKind, Manifest};
use super::view::{PluginsSnapshot, StatusValue};
use super::{Asset, PluginError, PluginHost};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::store::{Store, StoreError};
use crate::time::{Clock, Timer};
use crate::view::EventSink;
use serde_json::Value;
use std::sync::{Arc, OnceLock};

/// Why a call through the gateway gave no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GatewayError {
    /// The plugin, or the gateway's own check, refused or failed it (a missing workspace is
    /// [`PluginError::NotFound`]).
    #[error(transparent)]
    Plugin(#[from] PluginError),
    /// A rule refused adding or removing the plugin.
    #[error(transparent)]
    Refused(#[from] ChangeRefusal),
    /// Another change of the same workspace's plugins is under way; try again.
    #[error("busy: another change of this workspace's plugins is in progress")]
    Busy,
    /// The store failed while the gateway checked the call.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<ChangeError> for GatewayError {
    fn from(e: ChangeError) -> Self {
        match e {
            ChangeError::Plugin(e) => e.into(),
            ChangeError::Refused(e) => e.into(),
        }
    }
}

/// The server's way to plugins. Cheap to clone.
#[derive(Clone)]
pub struct PluginGateway {
    store: Arc<dyn Store>,
    host: Arc<dyn PluginHost>,
    clock: Arc<dyn Clock>,
    changing: hold::Changing,
    /// The views open, by who opened them ([`PluginGateway::view_opened`]).
    views: views::OpenViews,
    /// Where a workspace's entry on `workspaces` is published again after a plugin is added
    /// or removed ([`PluginGateway::with_sink`]); `None`: it is not.
    sink: Option<Arc<dyn EventSink>>,
    /// Where the grant changes go as Activity entries ([`PluginGateway::with_activity`]);
    /// `None`: they are not logged.
    activity: Option<Arc<dyn EventSink>>,
    /// Told after each change of an account grant ([`PluginGateway::on_account_grants`]).
    account_grants: Arc<OnceLock<accounts::AccountGrantsHook>>,
    /// Bounds a sign-out's wait for a busy workspace ([`PluginGateway::with_timer`]).
    timer: Option<Arc<dyn Timer>>,
}

impl PluginGateway {
    /// Has the gateway report each grant change (**Always allow**, `plugin.revoke`) to
    /// `sink` as an Activity entry ([`super::grant_log`]): the server passes the sink that
    /// records into the Activity log.
    #[must_use]
    pub fn with_activity(mut self, sink: Arc<dyn EventSink>) -> Self {
        self.activity = Some(sink);
        self
    }

    /// Has the gateway publish the workspace's entry on the topic `workspaces` after each
    /// [`PluginGateway::add`] and [`PluginGateway::remove`], so Home's cards follow the
    /// plugins of every workspace without being asked.
    #[must_use]
    pub fn with_sink(mut self, sink: Arc<dyn EventSink>) -> Self {
        self.sink = Some(sink);
        self
    }

    /// Publishes the workspace's entry after its plugins changed. Best effort: the change is
    /// recorded and the host told by now, and a store error here only leaves the card stale
    /// until the next change, so it never turns a recorded change into a failure.
    async fn publish_entry(&self, workspace: &WorkspaceSlug) {
        if let Some(sink) = &self.sink {
            let _ = crate::workspace_entry::publish_entry(
                &*self.store,
                &*self.host,
                &**sink,
                workspace,
            )
            .await;
        }
    }

    /// A gateway over `host`, checking calls against `store` (the engine's); `clock` dates
    /// the grants.
    pub fn new(store: Arc<dyn Store>, host: Arc<dyn PluginHost>, clock: Arc<dyn Clock>) -> Self {
        Self {
            store,
            host,
            clock,
            changing: Arc::default(),
            views: Arc::default(),
            sink: None,
            activity: None,
            account_grants: Arc::default(),
            timer: None,
        }
    }

    /// Refuses a workspace that does not exist.
    async fn check(&self, workspace: &WorkspaceSlug) -> Result<(), GatewayError> {
        match self.store.workspace(workspace).await? {
            Some(_) => Ok(()),
            None => Err(PluginError::not_found(
                NotFoundReason::UnknownWorkspace,
                format!("workspace {workspace}"),
            )
            .into()),
        }
    }

    /// Removes `plugin` from the workspace and stops its process there. Refused while another
    /// added plugin requires it.
    pub async fn remove(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<(), GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        check_remove(&self.host.found(), &added, plugin)?;
        added.retain(|g| g.plugin.as_str() != plugin);
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.publish_entry(workspace).await;
        Ok(())
    }

    /// The workspace's plugins, added and available, as the topic's snapshot; starts nothing.
    pub async fn list(&self, workspace: &WorkspaceSlug) -> Result<PluginsSnapshot, GatewayError> {
        self.check(workspace).await?;
        Ok(self.host.snapshot(workspace))
    }

    /// The snapshot of `workspace/<slug>/plugins`; starts, in the background, the added
    /// plugins whose status items need a value.
    pub async fn snapshot(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<PluginsSnapshot, GatewayError> {
        self.check(workspace).await?;
        let snapshot = self.host.snapshot(workspace);
        self.host.warm(workspace);
        Ok(snapshot)
    }

    /// A view's `call`: `handler` on the plugin's backend, with `args` (an object or `null`),
    /// made by `view` as the shell names it ([`PluginHost::call_view`]).
    pub async fn call(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        view: Option<&super::view_ref::ViewRef>,
        handler: &str,
        args: Value,
    ) -> Result<Value, GatewayError> {
        self.check(workspace).await?;
        Ok(self
            .host
            .call_view(workspace, plugin, view, handler, args)
            .await?)
    }

    /// [`PluginGateway::call`] whose progress reports reach `progress`
    /// ([`PluginHost::call_view_with_progress`]).
    pub async fn call_with_progress(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        view: Option<&super::view_ref::ViewRef>,
        handler: &str,
        args: Value,
        progress: super::handler_progress::ProgressSink,
    ) -> Result<Value, GatewayError> {
        self.check(workspace).await?;
        Ok(self
            .host
            .call_view_with_progress(workspace, plugin, view, handler, args, progress)
            .await?)
    }

    /// Asks a handler status item for its value again (also patched on the topic).
    pub async fn refresh_status(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        item: &str,
    ) -> Result<StatusValue, GatewayError> {
        self.check(workspace).await?;
        Ok(self.host.refresh_status(workspace, plugin, item).await?)
    }

    /// The source of a view module the plugin's manifest declares.
    pub async fn view_source(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        path: &str,
    ) -> Result<String, GatewayError> {
        self.check(workspace).await?;
        Ok(self.host.view_source(workspace, plugin, path).await?)
    }

    /// The folders the plugin's file selector may show in `workspace`
    /// ([`PluginHost::granted_roots`]); empty when it has none it could reach.
    pub async fn granted_roots(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<Vec<GrantedRoot>, GatewayError> {
        self.check(workspace).await?;
        Ok(self.host.granted_roots(workspace, plugin)?)
    }

    /// Whether `plugin` is added to `workspace` with `capability` in its recorded grant
    /// (`permissions.host`), that grant in force ([`InForce::held_back`]). Read from the store
    /// at each call, never from the manifest.
    pub async fn holds_host(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        capability: HostCapability,
    ) -> Result<bool, GatewayError> {
        self.check(workspace).await?;
        Ok(self
            .store
            .added_plugins(workspace)
            .await?
            .into_iter()
            .find(|g| g.plugin.as_str() == plugin)
            .filter(|g| self.host.held_back(g).is_none())
            .is_some_and(|g| g.permissions.host.contains(&capability)))
    }

    /// Where the copy of `plugin` found now lives ([`PluginHost::place_of`]): an install
    /// refuses an id a local folder's copy holds.
    pub fn place_of(&self, plugin: &str) -> Option<super::grant_place::GrantPlace> {
        self.host.place_of(plugin)
    }

    /// Why `grant`, read from the store, is held back: its copy is not the one found now
    /// ([`InForce::held_back`]). The question the readers outside the gateway ask.
    pub fn held_back(&self, grant: &PluginGrant) -> Option<String> {
        self.host.held_back(grant)
    }

    /// The grants of `workspace` in force, in the order added ([`InForce::in_force`]): what
    /// the readers that let a plugin act (links, slots, terminals, page watches) judge.
    pub(super) async fn added_in_force(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Vec<PluginGrant>, GatewayError> {
        let added = self.store.added_plugins(workspace).await?;
        Ok(self.host.in_force(added))
    }

    /// A plugin's store page. Instance-wide, like Settings › Marketplace; given `workspace`,
    /// with how its programs stood there when last detected
    /// ([`PluginDetails::program_checks`]), empty when it is not added there.
    pub async fn details(
        &self,
        plugin: &str,
        workspace: Option<&WorkspaceSlug>,
    ) -> Result<PluginDetails, GatewayError> {
        let mut details = self.host.details(plugin).await?;
        if let Some(ws) = workspace {
            self.check(ws).await?;
            details.program_checks = self
                .store
                .added_plugins(ws)
                .await?
                .into_iter()
                .find(|g| g.plugin.as_str() == plugin)
                .map(|g| g.program_checks)
                .unwrap_or_default();
        }
        Ok(details)
    }

    /// An image the plugin's manifest declares. Instance-wide.
    pub async fn asset(&self, plugin: &str, path: &str) -> Result<Asset, GatewayError> {
        Ok(self.host.asset(plugin, path).await?)
    }

    /// Restarts the plugin's process (the shell's **Reload**).
    pub async fn restart(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<(), GatewayError> {
        self.check(workspace).await?;
        Ok(self.host.restart(workspace, plugin).await?)
    }
}

#[path = "gateway_add.rs"]
mod add;

#[path = "gateway_component.rs"]
mod component;

#[path = "gateway_links.rs"]
mod links;

#[path = "gateway_slots.rs"]
mod slot_calls;

#[path = "gateway_programs.rs"]
mod programs;
pub use programs::RecheckReport;

#[path = "gateway_views.rs"]
mod views;

#[path = "gateway_watch.rs"]
mod watch;

#[path = "gateway_reload.rs"]
mod reload;

#[path = "gateway_new_asks.rs"]
mod new_asks;

#[cfg(test)]
#[path = "gateway_new_asks_tests.rs"]
mod new_asks_tests;

#[path = "gateway_folder.rs"]
mod folder;

#[path = "gateway_terminal.rs"]
pub mod terminal;
pub use slot_calls::{MAX_LOCALE, MAX_SEARCH_LIMIT, SearchQuery, SlotAnswer, check_locale};

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "gateway_programs_tests.rs"]
mod programs_tests;

#[cfg(test)]
#[path = "gateway_place_tests.rs"]
mod place_tests;

#[cfg(test)]
#[path = "gateway_backend_tests.rs"]
mod backend_tests;

#[cfg(test)]
#[path = "gateway_gained_backend_tests.rs"]
mod gained_backend_tests;

#[cfg(test)]
#[path = "gateway_grant_place_tests.rs"]
mod grant_place_tests;

#[cfg(test)]
#[path = "gateway_links_tests.rs"]
mod links_tests;

#[cfg(test)]
#[path = "gateway_reload_tests.rs"]
mod reload_tests;

#[path = "gateway_grant.rs"]
mod grant;

#[path = "gateway_accounts.rs"]
mod accounts;

#[cfg(test)]
#[path = "gateway_accounts_tests.rs"]
mod accounts_tests;

#[cfg(test)]
#[path = "gateway_grant_tests.rs"]
mod grant_tests;

#[path = "gateway_hold.rs"]
mod hold;
pub use hold::UninstallHold;

#[path = "gateway_install.rs"]
mod install;

#[cfg(test)]
#[path = "gateway_install_tests.rs"]
mod install_tests;
