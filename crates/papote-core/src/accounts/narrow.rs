//! A token for one plugin's grant (design: Connected accounts › 5.4, 8): never wider than the
//! scopes the person granted that plugin.
//!
//! - **A provider that narrows** ([`Provider::narrows`]: Google, Microsoft) is asked for a token
//!   of the grant's scopes only, by a renewal with `scope=<the grant's scopes>` (RFC 6749 § 6).
//!   That token is cached per account and scope set, apart from the account's own; a rotated
//!   refresh token in the answer stands for the whole account and is saved before the token is
//!   used. An answer whose scopes are wider than those asked is not used.
//! - **A provider that cannot** (Meta) has one token per account. Its grants are then asked and
//!   sized by the account's actual scopes ([`grant_scopes`]), and a token is refused while the
//!   account holds a scope its grant does not cover ([`beyond_grant`]): the plugin is asked
//!   again, on a new card, when the account gains scopes.

use super::access::{AccessToken, log_unsure};
use super::catalogue::Provider;
use super::ports::AccountError;
use super::record::AccountStatus;
use super::service::{AccountService, find_provider, lock};
use crate::ids::AccountId;
use crate::oauth::OAuthTokens;
use crate::permission_items::Size;
use crate::secret_store::saved;

/// The scopes' values a token narrowed to `granted` (scopes as a grant names them) asks: each
/// once, sorted, so one set has one cache entry; the provider's base scopes for a grant of none.
pub fn narrowed_scopes(provider: &Provider, granted: &[String]) -> Vec<String> {
    let mut values: Vec<String> = if granted.is_empty() {
        provider
            .base_scopes
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
    } else {
        granted
            .iter()
            .map(|s| provider.scope_value(s).to_owned())
            .collect()
    };
    values.sort();
    values.dedup();
    values
}

/// Whether `held` (a scope as the provider wrote it back) is one of `granted`.
fn covered(provider: &Provider, held: &str, granted: &[String]) -> bool {
    let held = [held.to_owned()];
    granted
        .iter()
        .any(|g| Provider::grants(&held, provider.scope_value(g)))
}

/// The scopes of `account_scopes` (the account's, as the provider wrote them) that `granted`
/// (as a grant names them) does not cover: what one token of a provider that cannot narrow
/// lets a plugin do beyond its grant.
pub fn beyond_grant(
    provider: &Provider,
    account_scopes: &[String],
    granted: &[String],
) -> Vec<String> {
    account_scopes
        .iter()
        .filter(|s| !covered(provider, s, granted))
        .cloned()
        .collect()
}

/// The scopes a grant of an account takes when `asked` is asked: `asked`, and, for a provider
/// that cannot narrow, every scope the account holds beyond them (by short name where the
/// catalogue lists it), so the card is sized and the grant recorded by what its token can do.
pub fn grant_scopes(
    provider: &Provider,
    asked: &[String],
    account_scopes: &[String],
) -> Vec<String> {
    let mut scopes = asked.to_vec();
    if provider.narrows {
        return scopes;
    }
    for held in beyond_grant(provider, account_scopes, asked) {
        let name = provider.scope(&held).map_or(held.as_str(), |s| s.short);
        if !scopes.iter().any(|s| s == name) {
            scopes.push(name.to_owned());
        }
    }
    scopes
}

/// The catalogue's scopes above small that `got` holds and `wanted` does not: a narrowing the
/// provider did not honour.
fn wider_than_asked(provider: &Provider, wanted: &[String], got: &[String]) -> Vec<&'static str> {
    provider
        .scopes
        .iter()
        .filter(|s| s.size != Size::Small)
        .filter(|s| Provider::grants(got, s.value) && !Provider::grants(wanted, s.value))
        .map(|s| s.short)
        .collect()
}

impl AccountService {
    /// The token of `id` for a plugin granted it with `granted` (scopes as the grant names
    /// them): narrowed to those scopes when the provider narrows, the account's own otherwise
    /// (the caller checks the grant covers the account's scopes then). Errors as
    /// [`AccountService::access_token`]; [`AccountError::Unavailable`] too when the provider
    /// answered a token wider than asked, which is not used.
    pub async fn grant_token(
        &self,
        id: &AccountId,
        granted: &[String],
    ) -> Result<AccessToken, AccountError> {
        let account = self.row(id).await?;
        let entry = find_provider(&account.provider)?;
        if !entry.narrows {
            return self.access_token(id).await;
        }
        let wanted = narrowed_scopes(entry, granted);
        let now = self.ports.clock.now();
        let (hit, mark) = {
            let cache = lock(&self.cache);
            (cache.narrowed_at(id, &wanted, now), cache.mark(id))
        };
        if let Some(token) = hit {
            return self.unless_locked(token).await;
        }
        if account.status == AccountStatus::NeedsSignIn {
            let words = account
                .status_words
                .as_deref()
                .unwrap_or(super::access::NOT_SIGNED_IN);
            return Err(AccountError::NeedsSignIn(words.to_owned()));
        }
        // In the account's turn: a rotated refresh token is never raced by another renewal.
        let turn = self.turn(id);
        let _turn = turn.lock().await;
        let again = lock(&self.cache).narrowed_at(id, &wanted, now);
        if let Some(token) = again {
            // Another reader narrowed it while this one waited.
            return self.unless_locked(token).await;
        }
        let tokens = self.tokens_of(&account).await?;
        let secret = self.renewal_secret(&account, entry, &tokens).await?;
        let narrowed = match self
            .ports
            .oauth
            .narrow(entry, &tokens, secret.as_ref(), &wanted, now)
            .await
        {
            Ok(narrowed) => narrowed,
            Err(AccountError::NeedsSignIn(words)) => {
                return Err(self.needs_sign_in(&account, &words).await);
            }
            Err(e) => return Err(e),
        };
        if narrowed.refresh_token.is_some() && narrowed.refresh_token != tokens.refresh_token {
            // Rotated: it stands for the whole account, and is saved before anything is used.
            let kept = OAuthTokens {
                refresh_token: narrowed.refresh_token.clone(),
                ..tokens
            };
            // Saved but not sure to survive a power cut: the store holds it, so it is used.
            let unsure = saved(self.save_tokens(id, &kept).await)?;
            log_unsure(
                "its access was narrowed, its rotated refresh token kept",
                unsure,
            );
        }
        let wider = wider_than_asked(entry, &wanted, &narrowed.scopes);
        if !wider.is_empty() {
            return Err(AccountError::Unavailable(format!(
                "{} answered a token wider than this plugin's grant (it also holds {}), so it \
                 was not used",
                entry.name,
                wider.join(", ")
            )));
        }
        let token = AccessToken::of(&narrowed);
        lock(&self.cache).keep_narrowed(id, wanted, mark, &token)?;
        Ok(token)
    }
}
