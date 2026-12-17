//! An account's access token, read only through [`AccountService::access_token`] (design:
//! Connected accounts › 4.5, 4.6):
//!
//! - Served from memory until it nears its expiry ([`REFRESH_MARGIN`]); **Lock** and sign-out
//!   empty the cache, so a locked store serves no token.
//! - Renewed first when it nears its expiry, or after the provider rejected it
//!   ([`AccountService::mark_rejected`], compared by value). One renewal at a time per account:
//!   a second caller reads the blob again after its turn and uses the token the first got.
//! - A rotated refresh token is saved **before** the new access token is used; a save that
//!   fails is an error, never a silent loss.
//! - The provider refusing the renewal, a token expired with nothing to renew it, or the
//!   client secret gone, turn the account to *needs sign-in*. A provider out of reach lets a
//!   token not yet expired go out as it is.

use super::catalogue::{Provider, RefreshKind};
use super::id::AccountSecret;
use super::ports::AccountError;
use super::record::{Account, AccountStatus};
use super::service::{AccountService, find_provider, lock};
use crate::ids::AccountId;
use crate::oauth::{ClientAuth, ClientRef, OAuthTokens, REFRESH_MARGIN};
use crate::secret_store::SecretText;
use crate::time::Timestamp;
use std::time::Duration;

/// What an account with no tokens says.
pub const NOT_SIGNED_IN: &str = "this account has no sign-in left: reconnect it";

/// What a token expired with nothing to renew it says.
pub const EXPIRED: &str = "the sign-in has expired: reconnect the account";

/// A token to send, and when it expires. `Debug` never prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessToken {
    /// `Authorization: Bearer <value>`.
    pub value: SecretText,
    /// When it expires, when the provider said.
    pub expires_at: Option<Timestamp>,
}

impl AccessToken {
    fn of(tokens: &OAuthTokens) -> Self {
        Self {
            value: tokens.access_token.clone(),
            expires_at: tokens.expires_at,
        }
    }

    fn fresh_at(&self, now: Timestamp) -> bool {
        let margin = i64::try_from(REFRESH_MARGIN.as_millis()).unwrap_or(i64::MAX);
        self.expires_at
            .is_none_or(|at| at.0 > now.0.saturating_add(margin))
    }
}

impl AccountService {
    /// The token to send for `id` now. [`AccountError::NotFound`] once signed out,
    /// [`AccountError::Locked`] while the store is locked, [`AccountError::NeedsSignIn`] when
    /// the person must reconnect, [`AccountError::Unavailable`] when the provider is out of
    /// reach and the token cannot be used meanwhile.
    pub async fn access_token(&self, id: &AccountId) -> Result<AccessToken, AccountError> {
        let now = self.ports.clock.now();
        if let Some(token) = lock(&self.cache).get(id).filter(|t| t.fresh_at(now)) {
            return Ok(token.clone());
        }
        let account = self.row(id).await?;
        let entry = find_provider(&account.provider)?;
        if account.status == AccountStatus::NeedsSignIn {
            let words = account.status_words.as_deref().unwrap_or(NOT_SIGNED_IN);
            return Err(AccountError::NeedsSignIn(words.to_owned()));
        }
        let tokens = self.tokens_of(&account).await?;
        let stale = self.is_stale(id, &tokens.access_token);
        let expired = tokens.expires_within(now, Duration::ZERO);
        let renewable =
            tokens.refresh_token.is_some() && entry.refresh == RefreshKind::RefreshToken;
        if !stale && !tokens.needs_refresh(now) && (!expired || renewable) {
            return Ok(self.remember(id, &tokens));
        }
        match self.renew(&account, entry, &tokens.access_token).await {
            Err(AccountError::Unavailable(_)) if !stale && !expired => {
                Ok(self.remember(id, &tokens))
            }
            other => other,
        }
    }

    /// The provider answered `401` to a request that carried `sent`: the next read renews the
    /// token, unless another renewed it meanwhile. No token is ever in the report itself.
    pub fn mark_rejected(&self, id: &AccountId, sent: &SecretText) {
        lock(&self.stale).insert(id.clone(), sent.clone());
        let mut cache = lock(&self.cache);
        if cache.get(id).is_some_and(|t| t.value == *sent) {
            cache.remove(id);
        }
    }

    /// Forgets every token served: the store was locked.
    pub fn forget_tokens(&self) {
        lock(&self.cache).clear();
    }

    /// Forgets `id`'s cached token.
    pub(super) fn forget(&self, id: &AccountId) {
        lock(&self.cache).remove(id);
    }

    fn remember(&self, id: &AccountId, tokens: &OAuthTokens) -> AccessToken {
        let token = AccessToken::of(tokens);
        lock(&self.cache).insert(id.clone(), token.clone());
        token
    }

    fn is_stale(&self, id: &AccountId, current: &SecretText) -> bool {
        lock(&self.stale).get(id).is_some_and(|s| s == current)
    }

    async fn row(&self, id: &AccountId) -> Result<Account, AccountError> {
        self.ports
            .store
            .account(id)
            .await?
            .ok_or_else(|| AccountError::NotFound(id.clone()))
    }

    /// `account`'s tokens; none left turns it to *needs sign-in*.
    async fn tokens_of(&self, account: &Account) -> Result<OAuthTokens, AccountError> {
        match self.read_tokens(&account.id).await? {
            Some(tokens) => Ok(tokens),
            None => Err(self.needs_sign_in(account, NOT_SIGNED_IN).await),
        }
    }

    /// `id`'s blob; `None` when there is none or it does not read.
    pub(super) async fn read_tokens(
        &self,
        id: &AccountId,
    ) -> Result<Option<OAuthTokens>, AccountError> {
        let key = AccountSecret::Tokens(id.clone());
        Ok(self
            .ports
            .secrets
            .get(&key)
            .await?
            .and_then(|blob| OAuthTokens::from_secret(&blob)))
    }

    /// Saves `id`'s blob.
    pub(super) async fn save_tokens(
        &self,
        id: &AccountId,
        tokens: &OAuthTokens,
    ) -> Result<(), AccountError> {
        let blob = tokens
            .to_secret()
            .map_err(|_| AccountError::Failed("the sign-in could not be kept".into()))?;
        let key = AccountSecret::Tokens(id.clone());
        self.ports.secrets.put(&key, Some(&blob)).await
    }

    async fn needs_sign_in(&self, account: &Account, words: &str) -> AccountError {
        self.set_needs_sign_in(account, words).await;
        AccountError::NeedsSignIn(words.to_owned())
    }

    /// Renews the tokens whose access token is `seen`, in the account's turn. When the saved
    /// one is no longer `seen`, another caller renewed it: it is used as it is.
    async fn renew(
        &self,
        account: &Account,
        entry: &'static Provider,
        seen: &SecretText,
    ) -> Result<AccessToken, AccountError> {
        let turn = self.turn(&account.id);
        let _turn = turn.lock().await;
        let tokens = self.tokens_of(account).await?;
        if tokens.access_token != *seen {
            return Ok(self.remember(&account.id, &tokens));
        }
        if tokens.refresh_token.is_none() || entry.refresh != RefreshKind::RefreshToken {
            return Err(self.needs_sign_in(account, EXPIRED).await);
        }
        let secret = self.refresh_secret(entry, &tokens).await?;
        if tokens.client_auth == ClientAuth::SecretPost && secret.is_none() {
            let words = format!(
                "the {} client secret this account was connected with is no longer set: \
                 reconnect the account",
                entry.name
            );
            return Err(self.needs_sign_in(account, &words).await);
        }
        let now = self.ports.clock.now();
        let renewed = match self
            .ports
            .oauth
            .refresh(entry, &tokens, secret.as_ref(), now)
            .await
        {
            Ok(renewed) => renewed,
            Err(AccountError::NeedsSignIn(words)) => {
                return Err(self.needs_sign_in(account, &words).await);
            }
            Err(e) => return Err(e),
        };
        self.save_tokens(&account.id, &renewed).await?;
        lock(&self.stale).remove(&account.id);
        let Some(mut row) = self.ports.store.account(&account.id).await? else {
            // Signed out meanwhile: what was just saved goes too.
            let key = AccountSecret::Tokens(account.id.clone());
            self.ports.secrets.put(&key, None).await?;
            return Err(AccountError::NotFound(account.id.clone()));
        };
        row.expires_at = renewed.expires_at;
        row.refreshed_at = Some(now);
        row.scopes.clone_from(&renewed.scopes);
        self.ports.store.put_account(&row).await?;
        Ok(self.remember(&account.id, &renewed))
    }

    /// The client secret a renewal sends: the person's own when the tokens came through their
    /// client, Papote's shipped one otherwise; `None` for a public client.
    async fn refresh_secret(
        &self,
        entry: &'static Provider,
        tokens: &OAuthTokens,
    ) -> Result<Option<SecretText>, AccountError> {
        if tokens.client_auth != ClientAuth::SecretPost {
            return Ok(None);
        }
        match tokens.client {
            Some(ClientRef::Shipped) => Ok(entry
                .shipped_client
                .and_then(|c| c.secret)
                .map(SecretText::new)),
            _ => {
                let key = AccountSecret::ClientSecret(entry.provider_id());
                self.ports.secrets.get(&key).await
            }
        }
    }
}
