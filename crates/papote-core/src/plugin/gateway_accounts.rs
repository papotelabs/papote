//! The gateway's changes of the accounts plugins are granted (design: Connected accounts › 5.2,
//! 4.7): one account granted with its scopes ([`PluginGateway::allow_account`]), and every
//! grant of an account removed in every workspace when it is signed out, or one plugin's in one
//! workspace (Settings' **Used by**), as the [`AccountGrants`] port of
//! [`crate::accounts::AccountService`]; and the hook told of every account grant change.

use super::grant::grant_in;
use super::hold::Hold;
use super::{GatewayError, PluginGateway};
use crate::accounts::{AccountError, AccountGrants, AccountKey, GrantsReservation, ProviderId};
use crate::ids::WorkspaceSlug;
use crate::permission_items::{Item, Kind};
use crate::plugin::PluginError;
use crate::plugin::activity::{Activity, ActivityInterface};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::grant_log;
use crate::plugin::names::{GrantOwner, PluginId};
use crate::time::Timer;
use async_trait::async_trait;
use futures_util::future::{Either, select};
use std::sync::Arc;
use std::time::Duration;

/// How long a sign-out waits for another change of a workspace's plugins to end.
const HOLD_WAIT_MS: u64 = 10_000;

impl PluginGateway {
    /// Adds the account `item` (`account:<provider>/<key>`) to the plugin's Granted list in
    /// `workspace` with exactly `scopes`, the ones the person allowed (all or none): scopes
    /// recorded before are replaced. The host is told, so a running plugin's next request
    /// carrying the account is judged by it. Returns whether the grant changed.
    pub async fn allow_account(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        item: &Item,
        scopes: &[String],
        origin: GrantOrigin,
    ) -> Result<bool, GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = grant_in(&mut added, workspace, plugin)?;
        let changed = grant
            .grant_account(item.clone(), scopes.to_vec(), origin)
            .map_err(PluginError::Invalid)?;
        if !changed {
            return Ok(false);
        }
        let owner = GrantOwner::from(&grant.plugin);
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.log_grant(&[grant_log::item_granted(workspace, &owner, item)]);
        Ok(true)
    }

    /// The workspace's plugins held for one change, waiting (up to [`HOLD_WAIT_MS`]) while
    /// another change of them is under way: a sign-out must not fail half done for it.
    pub(super) async fn hold_waiting(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<Hold, GatewayError> {
        let held = self.hold_when_free(workspace);
        let Some(timer) = &self.timer else {
            return Ok(held.await);
        };
        let limit = timer.sleep(Duration::from_millis(HOLD_WAIT_MS));
        match select(Box::pin(held), limit).await {
            Either::Left((hold, _)) => Ok(hold),
            Either::Right(_) => Err(GatewayError::Busy),
        }
    }

    /// Has a sign-out stop waiting for a busy workspace's plugins once `timer` says
    /// [`HOLD_WAIT_MS`] have passed (the server passes its runtime's), answering
    /// [`GatewayError::Busy`] then. Without one it waits for the release however long it takes.
    #[must_use]
    pub fn with_timer(mut self, timer: Arc<dyn Timer>) -> Self {
        self.timer = Some(timer);
        self
    }

    /// Takes the account `<provider>/<key>` out of every plugin's Granted list in `workspace`,
    /// with its scopes, the workspace's plugins being held by the caller. Blocked lists are the
    /// person's and stay. How many grants it removed.
    async fn remove_account_in(
        &self,
        workspace: &WorkspaceSlug,
        provider: &str,
        key: &str,
    ) -> Result<usize, GatewayError> {
        let mut added = self.store.added_plugins(workspace).await?;
        let mut entries = Vec::new();
        for grant in &mut added {
            if let Some(item) = grant.granted_account(provider, key)
                && grant.remove_granted(&item)
            {
                let owner = GrantOwner::from(&grant.plugin);
                entries.push(grant_log::item_removed(workspace, &owner, &item));
            }
        }
        if entries.is_empty() {
            return Ok(0);
        }
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.log_grant(&entries);
        Ok(entries.len())
    }

    /// Has `hook` called after each change of a plugin's account grant, from any path (a
    /// card, the agent's `papote.request_permission`, the plugin's page, a sign-out, a
    /// revoke from Settings), once the change is recorded: the server republishes the topic
    /// `accounts`, whose **Used by** reads the grants. Set once; a later hook is ignored.
    pub fn on_account_grants(&self, hook: Arc<dyn Fn() + Send + Sync>) {
        let _ = self.account_grants.set(hook);
    }

    /// Calls the hook when `entries`, the grant changes just recorded, touch an account item
    /// (`account`, `blocked:account`, `unblocked:account`).
    pub(super) fn tell_account_grants(&self, entries: &[Activity]) {
        let account = Kind::Account.as_str();
        let touches = entries.iter().any(|e| {
            e.interface == ActivityInterface::Grant
                && e.reason
                    .as_deref()
                    .is_some_and(|r| r.rsplit(':').next() == Some(account))
        });
        if let (true, Some(hook)) = (touches, self.account_grants.get()) {
            hook();
        }
    }

    /// Takes the account `<provider>/<key>` out of `plugin`'s Granted list in `workspace`, with
    /// its scopes (Settings › Connected accounts › **Used by**). The host is told, so a running
    /// plugin loses it at once, and the removal is an Activity entry. `false` when the plugin
    /// is not added there or was not granted the account: nothing changed.
    async fn remove_account_of(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        provider: &str,
        key: &str,
    ) -> Result<bool, GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold_waiting(workspace).await?;
        let mut added = self.store.added_plugins(workspace).await?;
        let Some(grant) = added.iter_mut().find(|g| g.plugin == *plugin) else {
            return Ok(false);
        };
        let Some(item) = grant.granted_account(provider, key) else {
            return Ok(false);
        };
        if !grant.remove_granted(&item) {
            return Ok(false);
        }
        let owner = GrantOwner::from(&grant.plugin);
        let entry = grant_log::item_removed(workspace, &owner, &item);
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        self.log_grant(&[entry]);
        Ok(true)
    }
}

/// Hears that an account grant changed somewhere.
pub(super) type AccountGrantsHook = Arc<dyn Fn() + Send + Sync>;

/// A gateway error as the accounts' words.
fn account_error(e: GatewayError) -> AccountError {
    match e {
        GatewayError::Busy => AccountError::Failed(
            "the plugins of a workspace were being changed: try again in a moment".into(),
        ),
        // An unknown workspace, named by the caller.
        e @ GatewayError::Plugin(PluginError::NotFound { .. }) => {
            AccountError::Invalid(e.to_string())
        }
        other => AccountError::Store(other.to_string()),
    }
}

#[async_trait]
impl AccountGrants for PluginGateway {
    /// Every workspace in turn: the account's grants go, the host is told (a running plugin
    /// loses the account at once) and each removal is an Activity entry.
    async fn remove_all(
        &self,
        provider: &ProviderId,
        key: &AccountKey,
    ) -> Result<usize, AccountError> {
        let reservation = self.reserve().await?;
        self.remove_reserved(provider, key, &reservation).await
    }

    /// Every workspace's plugins held, one after the other, each waited for (up to
    /// [`HOLD_WAIT_MS`] with a timer): all or none, a workspace that stays busy releases the
    /// ones taken.
    async fn reserve(&self) -> Result<GrantsReservation, AccountError> {
        let workspaces = self
            .store
            .workspaces()
            .await
            .map_err(|e| AccountError::Store(e.to_string()))?;
        let mut slugs = Vec::with_capacity(workspaces.len());
        let mut holds = Vec::with_capacity(workspaces.len());
        for workspace in workspaces {
            holds.push(
                self.hold_waiting(&workspace.slug)
                    .await
                    .map_err(account_error)?,
            );
            slugs.push(workspace.slug);
        }
        Ok(GrantsReservation::new(slugs, holds))
    }

    async fn remove_reserved(
        &self,
        provider: &ProviderId,
        key: &AccountKey,
        reservation: &GrantsReservation,
    ) -> Result<usize, AccountError> {
        let mut removed = 0;
        for workspace in reservation.workspaces() {
            removed += self
                .remove_account_in(workspace, provider.as_str(), key.as_str())
                .await
                .map_err(account_error)?;
        }
        Ok(removed)
    }

    /// One plugin's grant of the account in one workspace.
    async fn remove_one(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        provider: &ProviderId,
        key: &AccountKey,
    ) -> Result<bool, AccountError> {
        self.remove_account_of(workspace, plugin, provider.as_str(), key.as_str())
            .await
            .map_err(account_error)
    }
}
