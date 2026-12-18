//! The gateway's changes of the accounts plugins are granted (design: Connected accounts › 5.2,
//! 4.7): one account granted with its scopes ([`PluginGateway::allow_account`]), and every
//! grant of an account removed in every workspace when it is signed out, or one plugin's in one
//! workspace (Settings' **Used by**), as the [`AccountGrants`] port of
//! [`crate::accounts::AccountService`]; and the hook told of every account grant change.

use super::grant::grant_in;
use super::hold::Hold;
use super::{GatewayError, PluginGateway};
use crate::accounts::{AccountError, AccountGrants, AccountKey, ProviderId};
use crate::ids::WorkspaceSlug;
use crate::permission_items::{Item, Kind};
use crate::plugin::PluginError;
use crate::plugin::activity::{Activity, ActivityInterface};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::grant_log;
use crate::plugin::names::{GrantOwner, PluginId};
use async_trait::async_trait;
use std::sync::Arc;
use std::task::Poll;

/// How long a sign-out waits for another change of a workspace's plugins to end.
const HOLD_WAIT_MS: i64 = 10_000;

/// Most tries at that hold, so a clock that does not move (a test's) cannot make it wait forever.
const HOLD_TRIES: usize = 100_000;

/// Lets the other tasks run once.
async fn yield_now() {
    let mut yielded = false;
    std::future::poll_fn(|cx| {
        if yielded {
            Poll::Ready(())
        } else {
            yielded = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await;
}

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
    async fn hold_waiting(&self, workspace: &WorkspaceSlug) -> Result<Hold, GatewayError> {
        let start = self.clock.now();
        for _ in 0..HOLD_TRIES {
            match self.hold(workspace) {
                Err(GatewayError::Busy) if self.clock.now().0 - start.0 < HOLD_WAIT_MS => {
                    yield_now().await;
                }
                other => return other,
            }
        }
        Err(GatewayError::Busy)
    }

    /// Takes the account `<provider>/<key>` out of every plugin's Granted list in `workspace`,
    /// with its scopes. Blocked lists are the person's and stay. How many grants it removed.
    async fn remove_account_in(
        &self,
        workspace: &WorkspaceSlug,
        provider: &str,
        key: &str,
    ) -> Result<usize, GatewayError> {
        let _hold = self.hold_waiting(workspace).await?;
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
        let workspaces = self
            .store
            .workspaces()
            .await
            .map_err(|e| AccountError::Store(e.to_string()))?;
        let mut removed = 0;
        for workspace in workspaces {
            removed += self
                .remove_account_in(&workspace.slug, provider.as_str(), key.as_str())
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
