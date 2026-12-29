//! Sign-out (design: Connected accounts › 4.7): the grant withdrawn at the provider when the
//! person asks (best effort), the account's grants removed in every workspace (decided, § 10
//! Q6), then its tokens, its cached token and its row. A failed revoke keeps nothing: the
//! account is removed all the same and the outcome says what to do.

use super::catalogue::{Provider, Revoke, provider};
use super::id::AccountSecret;
use super::ports::{AccountError, AccountNews};
use super::service::{AccountService, lock};
use crate::ids::{AccountId, WorkspaceSlug};
use crate::oauth::OAuthTokens;
use crate::plugin::names::PluginId;
use crate::secret_store::saved;

/// How a sign-out went. The account is gone whatever `revoked` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignOutOutcome {
    /// Whether the provider withdrew Papote's access.
    pub revoked: bool,
    /// Why not, or where the person withdraws it themselves.
    pub words: Option<String>,
    /// How many grants of the account were removed, across the workspaces.
    pub grants_removed: usize,
}

impl AccountService {
    /// Signs `id` out, revoking at the provider when `revoke`. Refused while the store is
    /// locked: the tokens could not be removed, nor revoked.
    pub async fn sign_out(
        &self,
        id: &AccountId,
        revoke: bool,
    ) -> Result<SignOutOutcome, AccountError> {
        if self.ports.secrets.is_locked().await {
            return Err(AccountError::Locked);
        }
        let turn = self.turn(id);
        let _turn = turn.lock().await;
        let account = self
            .ports
            .store
            .account(id)
            .await?
            .ok_or_else(|| AccountError::NotFound(id.clone()))?;
        let tokens_key = AccountSecret::Tokens(id.clone());
        // Every workspace's grants are held before anything is revoked: a busy workspace
        // fails the sign-out here, with the account still signed in at the provider.
        let reservation = self.ports.grants.reserve().await?;
        let (revoked, words) = match (revoke, provider(account.provider.as_str())) {
            (true, Some(entry)) => {
                let tokens = self
                    .ports
                    .secrets
                    .get(&tokens_key)
                    .await?
                    .and_then(|blob| OAuthTokens::from_secret(&blob));
                self.revoke(entry, tokens.as_ref()).await
            }
            _ => (false, None),
        };
        // The processes granted the account are told while their grants still say so: once
        // the grants are gone, nothing names who held it.
        self.announce(AccountNews::SigningOut {
            account: id.clone(),
            target: account.target(),
        });
        // The grants go before the row: were the row gone and the grants left, reconnecting
        // the same account would bring them back without a card.
        let grants_removed = self
            .ports
            .grants
            .remove_reserved(&account.provider, &account.key, &reservation)
            .await?;
        drop(reservation);
        // Removed but not sure to stay removed after a power cut: the account is signed out all
        // the same (no token served, no row left), and the doubt goes to the log, since the
        // page that asked loses the account's row with it.
        let unsure = saved(self.ports.secrets.put(&tokens_key, None).await)?;
        self.forget(id);
        self.ports.store.remove_account(id).await?;
        lock(&self.stale).remove(id);
        self.changed(&account, None);
        super::access::log_unsure(id, "signed out", unsure);
        Ok(SignOutOutcome {
            revoked,
            words,
            grants_removed,
        })
    }

    /// Takes the account `id` from `plugin` in `workspace` only (Settings › Connected accounts ›
    /// **Used by**): the account stays, and so do its other grants. Whether a grant was
    /// removed; [`AccountError::NotFound`] for an unknown account. Readable while the store is
    /// locked: grants hold no secret.
    pub async fn revoke_grant(
        &self,
        id: &AccountId,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<bool, AccountError> {
        let account = self.account(id).await?;
        self.ports
            .grants
            .remove_one(workspace, plugin, &account.provider, &account.key)
            .await
    }

    /// Withdraws `tokens` at `entry`: whether it did, and the words when not.
    async fn revoke(
        &self,
        entry: &'static Provider,
        tokens: Option<&OAuthTokens>,
    ) -> (bool, Option<String>) {
        let name = entry.name;
        let yourself = entry
            .consent_page
            .map(|page| format!(": remove Papote's access yourself at {page}"))
            .unwrap_or_default();
        if entry.revoke == Revoke::None {
            return (
                false,
                Some(format!(
                    "{name} has no way for Papote to withdraw its access{yourself}"
                )),
            );
        }
        let Some(tokens) = tokens else {
            return (
                false,
                Some(format!("no sign-in was left to revoke at {name}{yourself}")),
            );
        };
        match self.ports.oauth.revoke(entry, tokens).await {
            Ok(()) => (true, None),
            Err(e) => (
                false,
                Some(format!(
                    "{name} did not confirm the revoke ({e}); the account is removed from Papote \
                     all the same{yourself}"
                )),
            ),
        }
    }
}
