//! Fakes of the accounts' ports, for tests here and in other crates (feature `fakes`): rows
//! and secrets in memory, a provider that answers from a script and records what it was
//! asked, and grants that record what was removed.

use super::catalogue::Provider;
use super::id::{AccountKey, AccountSecret, ProviderId};
use super::ports::{
    AccountError, AccountGrants, AccountOAuth, AccountSecrets, AccountStore, ConnectPlan,
    ConnectSession, Connected, GrantsReservation,
};
use super::record::{Account, OwnClient};
use crate::ids::{AccountId, WorkspaceSlug};
use crate::oauth::OAuthTokens;
use crate::plugin::names::PluginId;
use crate::secret_store::SecretText;
use crate::time::Timestamp;
use async_trait::async_trait;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A test that panicked while holding the lock already failed; keep going with the data.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The rows, in memory. Refuses two accounts of one provider with the same key or subject, as
/// the SQLite store does.
#[derive(Default)]
pub struct FakeAccountStore {
    accounts: Mutex<BTreeMap<AccountId, Account>>,
    clients: Mutex<Vec<OwnClient>>,
    /// Every `put_account` fails while set.
    pub fail_puts: AtomicBool,
}

#[async_trait]
impl AccountStore for FakeAccountStore {
    async fn accounts(&self) -> Result<Vec<Account>, AccountError> {
        let mut all: Vec<Account> = lock(&self.accounts).values().cloned().collect();
        all.sort_by(|a, b| (&a.provider, &a.key).cmp(&(&b.provider, &b.key)));
        Ok(all)
    }

    async fn account(&self, id: &AccountId) -> Result<Option<Account>, AccountError> {
        Ok(lock(&self.accounts).get(id).cloned())
    }

    async fn put_account(&self, account: &Account) -> Result<(), AccountError> {
        if self.fail_puts.load(Ordering::SeqCst) {
            return Err(AccountError::Store("the fake store fails".into()));
        }
        let mut accounts = lock(&self.accounts);
        let clash = accounts.values().any(|a| {
            a.id != account.id
                && a.provider == account.provider
                && (a.key == account.key || a.subject == account.subject)
        });
        if clash {
            return Err(AccountError::Store("an account clashes".into()));
        }
        accounts.insert(account.id.clone(), account.clone());
        Ok(())
    }

    async fn remove_account(&self, id: &AccountId) -> Result<(), AccountError> {
        lock(&self.accounts).remove(id);
        Ok(())
    }

    async fn own_clients(&self) -> Result<Vec<OwnClient>, AccountError> {
        Ok(lock(&self.clients).clone())
    }

    async fn put_own_client(&self, client: &OwnClient) -> Result<(), AccountError> {
        let mut clients = lock(&self.clients);
        clients.retain(|c| c.provider != client.provider);
        clients.push(client.clone());
        Ok(())
    }

    async fn remove_own_client(&self, provider: &ProviderId) -> Result<(), AccountError> {
        lock(&self.clients).retain(|c| c.provider != *provider);
        Ok(())
    }
}

/// The secret store, in memory, lockable.
#[derive(Default)]
pub struct FakeAccountSecrets {
    values: Mutex<HashMap<String, SecretText>>,
    /// Every read and write answers [`AccountError::Locked`] while set.
    pub locked: AtomicBool,
    /// Every write answers [`AccountError::Locked`] while set, reads still answer: the store
    /// locked between a read and a save.
    pub fail_puts: AtomicBool,
}

impl FakeAccountSecrets {
    /// The value of `secret`, read past the lock.
    pub fn peek(&self, secret: &AccountSecret) -> Option<SecretText> {
        lock(&self.values).get(&secret.key().to_string()).cloned()
    }

    /// The tokens of `id`, read past the lock.
    pub fn tokens(&self, id: &AccountId) -> Option<OAuthTokens> {
        self.peek(&AccountSecret::Tokens(id.clone()))
            .and_then(|b| OAuthTokens::from_secret(&b))
    }

    /// How many values are kept.
    pub fn len(&self) -> usize {
        lock(&self.values).len()
    }

    /// Whether none is kept.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[async_trait]
impl AccountSecrets for FakeAccountSecrets {
    async fn get(&self, secret: &AccountSecret) -> Result<Option<SecretText>, AccountError> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(AccountError::Locked);
        }
        Ok(self.peek(secret))
    }

    async fn put(
        &self,
        secret: &AccountSecret,
        value: Option<&SecretText>,
    ) -> Result<(), AccountError> {
        if self.locked.load(Ordering::SeqCst) || self.fail_puts.load(Ordering::SeqCst) {
            return Err(AccountError::Locked);
        }
        let key = secret.key().to_string();
        match value {
            Some(v) => lock(&self.values).insert(key, v.clone()),
            None => lock(&self.values).remove(&key),
        };
        Ok(())
    }

    async fn is_locked(&self) -> bool {
        self.locked.load(Ordering::SeqCst)
    }
}

/// The plugins' grants: records each account whose grants were removed.
#[derive(Default)]
pub struct FakeAccountGrants {
    removed: Mutex<Vec<(ProviderId, AccountKey)>>,
    /// Every removal fails while set.
    pub fail: AtomicBool,
    /// Every reservation fails while set, as a workspace that stays busy does.
    pub busy: AtomicBool,
}

impl FakeAccountGrants {
    /// The accounts whose grants were removed, in order.
    pub fn removed(&self) -> Vec<(ProviderId, AccountKey)> {
        lock(&self.removed).clone()
    }
}

#[async_trait]
impl AccountGrants for FakeAccountGrants {
    async fn reserve(&self) -> Result<GrantsReservation, AccountError> {
        if self.busy.load(Ordering::SeqCst) {
            return Err(AccountError::Failed("a workspace is busy".into()));
        }
        Ok(GrantsReservation::new(Vec::new(), ()))
    }

    async fn remove_reserved(
        &self,
        provider: &ProviderId,
        key: &AccountKey,
        _reservation: &GrantsReservation,
    ) -> Result<usize, AccountError> {
        self.remove_all(provider, key).await
    }

    async fn remove_all(
        &self,
        provider: &ProviderId,
        key: &AccountKey,
    ) -> Result<usize, AccountError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(AccountError::Store("the fake grants fail".into()));
        }
        lock(&self.removed).push((provider.clone(), key.clone()));
        Ok(2)
    }

    async fn remove_one(
        &self,
        _workspace: &WorkspaceSlug,
        _plugin: &PluginId,
        provider: &ProviderId,
        key: &AccountKey,
    ) -> Result<bool, AccountError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(AccountError::Store("the fake grants fail".into()));
        }
        lock(&self.removed).push((provider.clone(), key.clone()));
        Ok(true)
    }
}

/// A provider that answers from a script.
#[derive(Default)]
pub struct FakeAccountOAuth {
    finish: Arc<Mutex<Option<Result<Connected, AccountError>>>>,
    refreshes: Mutex<VecDeque<Result<OAuthTokens, AccountError>>>,
    revoke: Mutex<Option<AccountError>>,
    plans: Mutex<Vec<ConnectPlan>>,
    finished: Arc<Mutex<Vec<String>>>,
    /// The client secrets the refreshes were sent with.
    refresh_secrets: Mutex<Vec<Option<SecretText>>>,
    refreshed: AtomicUsize,
    revoked: AtomicUsize,
    narrowings: Mutex<VecDeque<Result<OAuthTokens, AccountError>>>,
    narrowed: Mutex<Vec<Vec<String>>>,
}

impl FakeAccountOAuth {
    /// What every finish answers.
    pub fn set_finish(&self, outcome: Result<Connected, AccountError>) {
        *lock(&self.finish) = Some(outcome);
    }

    /// What the next refresh answers; each is used once, in order.
    pub fn push_refresh(&self, outcome: Result<OAuthTokens, AccountError>) {
        lock(&self.refreshes).push_back(outcome);
    }

    /// Every revoke fails with `error`.
    pub fn fail_revoke(&self, error: AccountError) {
        *lock(&self.revoke) = Some(error);
    }

    /// The plans begun, in order.
    pub fn plans(&self) -> Vec<ConnectPlan> {
        lock(&self.plans).clone()
    }

    /// The callbacks' queries finished, in order.
    pub fn finished(&self) -> Vec<String> {
        lock(&self.finished).clone()
    }

    /// How many refreshes were asked.
    pub fn refreshed(&self) -> usize {
        self.refreshed.load(Ordering::SeqCst)
    }

    /// The client secret each refresh was sent with.
    pub fn refresh_secrets(&self) -> Vec<Option<SecretText>> {
        lock(&self.refresh_secrets).clone()
    }

    /// How many revokes were asked.
    pub fn revoked(&self) -> usize {
        self.revoked.load(Ordering::SeqCst)
    }

    /// What the next narrowing answers; each is used once, in order. With none scripted, a
    /// narrowing answers `narrow-<n>` (the `n`th asked) for the scopes asked, for an hour.
    pub fn push_narrow(&self, outcome: Result<OAuthTokens, AccountError>) {
        lock(&self.narrowings).push_back(outcome);
    }

    /// The scopes each narrowing asked, in order.
    pub fn narrowed(&self) -> Vec<Vec<String>> {
        lock(&self.narrowed).clone()
    }
}

/// The address a fake sign-in opens.
pub const FAKE_CONNECT_ADDRESS: &str = "https://accounts.example/authorize";

#[async_trait]
impl AccountOAuth for FakeAccountOAuth {
    fn begin(&self, plan: ConnectPlan) -> Result<Box<dyn ConnectSession>, AccountError> {
        lock(&self.plans).push(plan);
        Ok(Box::new(FakeSession {
            finish: self.finish.clone(),
            finished: self.finished.clone(),
        }))
    }

    async fn refresh(
        &self,
        _provider: &'static Provider,
        _tokens: &OAuthTokens,
        client_secret: Option<&SecretText>,
        _now: Timestamp,
    ) -> Result<OAuthTokens, AccountError> {
        self.refreshed.fetch_add(1, Ordering::SeqCst);
        lock(&self.refresh_secrets).push(client_secret.cloned());
        // Yields once, as a request does, so a second caller can queue behind the turn.
        let mut yielded = false;
        poll_fn(|cx| {
            if yielded {
                Poll::Ready(())
            } else {
                yielded = true;
                cx.waker().wake_by_ref();
                Poll::Pending
            }
        })
        .await;
        lock(&self.refreshes)
            .pop_front()
            .unwrap_or_else(|| Err(AccountError::Unavailable("no refresh scripted".into())))
    }

    async fn narrow(
        &self,
        _provider: &'static Provider,
        tokens: &OAuthTokens,
        _client_secret: Option<&SecretText>,
        scopes: &[String],
        now: Timestamp,
    ) -> Result<OAuthTokens, AccountError> {
        let n = {
            let mut asked = lock(&self.narrowed);
            asked.push(scopes.to_vec());
            asked.len()
        };
        if let Some(scripted) = lock(&self.narrowings).pop_front() {
            return scripted;
        }
        Ok(OAuthTokens {
            access_token: SecretText::new(format!("narrow-{n}")),
            expires_at: Some(Timestamp(now.0 + 3_600_000)),
            scopes: scopes.to_vec(),
            ..tokens.clone()
        })
    }

    async fn revoke(
        &self,
        _provider: &'static Provider,
        _tokens: &OAuthTokens,
    ) -> Result<(), AccountError> {
        self.revoked.fetch_add(1, Ordering::SeqCst);
        match lock(&self.revoke).clone() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

struct FakeSession {
    finish: Arc<Mutex<Option<Result<Connected, AccountError>>>>,
    finished: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl ConnectSession for FakeSession {
    fn address(&self) -> &str {
        FAKE_CONNECT_ADDRESS
    }

    async fn finish(&self, query: &str, _now: Timestamp) -> Result<Connected, AccountError> {
        lock(&self.finished).push(query.to_owned());
        lock(&self.finish)
            .clone()
            .unwrap_or_else(|| Err(AccountError::Failed("no finish scripted".into())))
    }
}
