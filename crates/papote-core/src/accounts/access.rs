//! An account's access token, read only through [`AccountService::access_token`] (design:
//! Connected accounts › 4.5, 4.6), or narrowed to a plugin's grant ([`super::narrow`]):
//!
//! - Served from memory until it nears its expiry ([`REFRESH_MARGIN`]); **Lock** and sign-out
//!   empty the cache, so a locked store serves no token. A read begun before a Lock never lands
//!   in the cache after it, nor is served ([`super::cache`]), and a hit is served only while the
//!   store is unlocked.
//! - Renewed first when it nears its expiry, or after the provider rejected it
//!   ([`AccountService::mark_rejected`], compared by value, at most once per account every
//!   [`REJECTION_INTERVAL`]). One renewal at a time per account: a second caller reads the blob
//!   again after its turn and uses the token the first got.
//! - A rotated refresh token is saved **before** the new access token is used; a save that
//!   fails is an error, never a silent loss. A save that only may not survive a power cut
//!   ([`AccountError::was_saved`]) is used as saved, its doubt logged ([`log_unsure`]).
//! - The provider refusing the renewal, a token expired with nothing to renew it, or the
//!   client secret gone, turn the account to *needs sign-in*. A provider out of reach lets a
//!   token not yet expired go out as it is.

use super::cache::Mark;
use super::catalogue::{Provider, RefreshKind};
use super::id::AccountSecret;
use super::ports::AccountError;
use super::record::{Account, AccountStatus};
use super::service::{AccountService, find_provider, lock};
use crate::ids::AccountId;
use crate::oauth::{ClientAuth, ClientRef, OAuthTokens, REFRESH_MARGIN};
use crate::secret_store::{SecretText, saved};
use crate::time::Timestamp;
use std::time::Duration;

/// Logs that the change `what` made to an account's tokens may not survive a power cut
/// (`unsure`), where the flow went on as saved and no answer can tell the person: a renewal (for
/// a plugin or an agent), a sign-out (whose page loses the account's row with it). Constant
/// words: neither the account's id nor the error (which may carry it) is written to the log.
pub(super) fn log_unsure(what: &'static str, unsure: Option<AccountError>) {
    if unsure.is_some() {
        eprintln!(
            "papote-core: account: {what}; saved, but it may not survive a power cut: the secret \
             store's folder could not be flushed to disk"
        );
    }
}

/// What an account with no tokens says.
pub const NOT_SIGNED_IN: &str = "this account has no sign-in left: reconnect it";

/// What a token expired with nothing to renew it says.
pub const EXPIRED: &str = "the sign-in has expired: reconnect the account";

/// The shortest time between two renewals a provider's `401` forces for one account: reports
/// in between are dropped, so a plugin that keeps meeting `401`s cannot make Papote renew in a
/// loop.
pub const REJECTION_INTERVAL: Duration = Duration::from_secs(30);

/// A token to send, and when it expires. `Debug` never prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessToken {
    /// `Authorization: Bearer <value>`.
    pub value: SecretText,
    /// When it expires, when the provider said.
    pub expires_at: Option<Timestamp>,
}

impl AccessToken {
    pub(super) fn of(tokens: &OAuthTokens) -> Self {
        Self {
            value: tokens.access_token.clone(),
            expires_at: tokens.expires_at,
        }
    }

    pub(super) fn fresh_at(&self, now: Timestamp) -> bool {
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
        let (hit, mark) = {
            let cache = lock(&self.cache);
            (cache.full_at(id, now), cache.mark(id))
        };
        if let Some(token) = hit {
            return self.unless_locked(token).await;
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
            return self.remember(id, &tokens, mark);
        }
        match self
            .renew(&account, entry, &tokens.access_token, mark)
            .await
        {
            Err(AccountError::Unavailable(_)) if !stale && !expired => {
                self.remember(id, &tokens, mark)
            }
            other => other,
        }
    }

    /// `token`, found in memory, unless the store is locked now: a cache the Lock has not
    /// emptied yet serves nothing, and is emptied.
    pub(super) async fn unless_locked(
        &self,
        token: AccessToken,
    ) -> Result<AccessToken, AccountError> {
        if self.ports.secrets.is_locked().await {
            self.forget_tokens();
            return Err(AccountError::Locked);
        }
        Ok(token)
    }

    /// The provider answered `401` to a request that carried `sent`: the next read renews the
    /// token, unless another renewed it meanwhile. At most one such report per account counts
    /// every [`REJECTION_INTERVAL`]; whether this one did. No token is ever in the report
    /// itself.
    pub fn mark_rejected(&self, id: &AccountId, sent: &SecretText) -> bool {
        let now = self.ports.clock.now();
        let interval = i64::try_from(REJECTION_INTERVAL.as_millis()).unwrap_or(i64::MAX);
        {
            let mut last = lock(&self.rejected_at);
            if last
                .get(id)
                .is_some_and(|at| now.0.saturating_sub(at.0) < interval)
            {
                return false;
            }
            last.insert(id.clone(), now);
        }
        lock(&self.stale).insert(id.clone(), sent.clone());
        lock(&self.cache).reject(id, sent);
        true
    }

    /// Forgets every token served: the store was locked. A read under way when it is called
    /// neither keeps nor serves what it gets.
    pub fn forget_tokens(&self) {
        lock(&self.cache).forget_all();
    }

    /// Forgets `id`'s cached tokens, its own and those narrowed.
    pub(super) fn forget(&self, id: &AccountId) {
        lock(&self.cache).forget(id);
    }

    fn remember(
        &self,
        id: &AccountId,
        tokens: &OAuthTokens,
        mark: Mark,
    ) -> Result<AccessToken, AccountError> {
        let token = AccessToken::of(tokens);
        lock(&self.cache).keep_full(id, mark, &token)?;
        Ok(token)
    }

    fn is_stale(&self, id: &AccountId, current: &SecretText) -> bool {
        lock(&self.stale).get(id).is_some_and(|s| s == current)
    }

    pub(super) async fn row(&self, id: &AccountId) -> Result<Account, AccountError> {
        self.ports
            .store
            .account(id)
            .await?
            .ok_or_else(|| AccountError::NotFound(id.clone()))
    }

    /// `account`'s tokens; none left turns it to *needs sign-in*.
    pub(super) async fn tokens_of(&self, account: &Account) -> Result<OAuthTokens, AccountError> {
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

    pub(super) async fn needs_sign_in(&self, account: &Account, words: &str) -> AccountError {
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
        mark: Mark,
    ) -> Result<AccessToken, AccountError> {
        let turn = self.turn(&account.id);
        let _turn = turn.lock().await;
        let tokens = self.tokens_of(account).await?;
        if tokens.access_token != *seen {
            return self.remember(&account.id, &tokens, mark);
        }
        let secret = self.renewal_secret(account, entry, &tokens).await?;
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
        // Saved but not sure to survive a power cut: the store holds the new tokens (a rotated
        // refresh token included), so they are used and the row follows. A renewal runs for a
        // plugin or an agent, never the person: the doubt goes to the log.
        let unsure = saved(self.save_tokens(&account.id, &renewed).await)?;
        lock(&self.stale).remove(&account.id);
        let Some(mut row) = self.ports.store.account(&account.id).await? else {
            // Signed out meanwhile: what was just saved goes too.
            let key = AccountSecret::Tokens(account.id.clone());
            saved(self.ports.secrets.put(&key, None).await)?;
            return Err(AccountError::NotFound(account.id.clone()));
        };
        row.expires_at = renewed.expires_at;
        row.refreshed_at = Some(now);
        row.scopes.clone_from(&renewed.scopes);
        self.ports.store.put_account(&row).await?;
        log_unsure("a token was renewed", unsure);
        self.remember(&account.id, &renewed, mark)
    }

    /// The client secret a renewal of `tokens` sends, after checking it can be made: a token
    /// with nothing to renew it, or whose client secret is gone, turns `account` to *needs
    /// sign-in*.
    pub(super) async fn renewal_secret(
        &self,
        account: &Account,
        entry: &'static Provider,
        tokens: &OAuthTokens,
    ) -> Result<Option<SecretText>, AccountError> {
        if tokens.refresh_token.is_none() || entry.refresh != RefreshKind::RefreshToken {
            return Err(self.needs_sign_in(account, EXPIRED).await);
        }
        let secret = self.refresh_secret(entry, tokens).await?;
        if tokens.client_auth == ClientAuth::SecretPost && secret.is_none() {
            let words = format!(
                "the {} client secret this account was connected with is no longer set: \
                 reconnect the account",
                entry.name
            );
            return Err(self.needs_sign_in(account, &words).await);
        }
        Ok(secret)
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
