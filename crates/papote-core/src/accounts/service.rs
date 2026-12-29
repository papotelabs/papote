//! [`AccountService`], the one way to the connected accounts (design: Connected accounts › 4):
//! the providers and the person's own clients, the accounts and their statuses, sign-out; its
//! tokens are read only through it ([`super::access`]), and a sign-in that came back is saved
//! through it ([`super::save`]).
//!
//! **Clients.** A provider is connected with the person's own client when they entered one,
//! else Papote's shipped one. No client ships yet (who registers the apps is still open), so
//! until then every provider needs the person's own client id, and its secret where the
//! provider wants one; [`needs_own_client_words`] says so.

use super::catalogue::{EXPIRES_SOON_DAYS, Provider, RefreshKind, provider, providers};
use super::id::{AccountSecret, ProviderId};
use super::ports::{
    AccountError, AccountGrants, AccountNews, AccountOAuth, AccountSecrets, AccountStore,
    ClientCredentials, NewsHook,
};
use super::record::{Account, AccountStatus, OwnClient};
use crate::ids::{AccountId, IdGen};
use crate::oauth::{ClientAuth, ClientRef};
use crate::secret_store::{MAX_VALUE_BYTES, SecretText, saved};
use crate::time::{Clock, Timestamp};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Longest client id the person may enter.
pub const MAX_CLIENT_ID: usize = 256;

const DAY_MS: i64 = 86_400_000;

/// What the service reaches.
#[derive(Clone)]
pub struct AccountPorts {
    /// The rows.
    pub store: Arc<dyn AccountStore>,
    /// The tokens and client secrets.
    pub secrets: Arc<dyn AccountSecrets>,
    /// The providers' endpoints.
    pub oauth: Arc<dyn AccountOAuth>,
    /// The plugins' grants.
    pub grants: Arc<dyn AccountGrants>,
    /// The time of a renewal, an expiry, a connect.
    pub clock: Arc<dyn Clock>,
    /// New account ids.
    pub ids: Arc<dyn IdGen>,
}

/// A provider as Settings shows it.
#[derive(Debug, Clone)]
pub struct ProviderState {
    /// The catalogue's entry.
    pub provider: &'static Provider,
    /// The person's own client, when they entered one.
    pub own_client: Option<OwnClient>,
    /// Why an account cannot be connected yet, in words that say what to enter where; `None`
    /// when it can.
    pub needs_own_client: Option<String>,
}

/// What a change of the person's client secret does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretChange {
    /// Keep the one saved, if any.
    Keep,
    /// Save this one.
    Set(SecretText),
    /// Remove it.
    Clear,
}

/// The connected accounts' service. Shared (`Arc`) by the server's methods, the plugin host and
/// the [`super::ConnectDesk`].
pub struct AccountService {
    pub(super) ports: AccountPorts,
    news: Mutex<Option<NewsHook>>,
    /// One renewal (or save, or sign-out) at a time per account.
    turns: Mutex<HashMap<AccountId, Arc<futures_util::lock::Mutex<()>>>>,
    /// Access tokens served, the account's own and those narrowed to a grant, until they near
    /// their expiry. Emptied by Lock.
    pub(super) cache: Mutex<super::cache::TokenCache>,
    /// Access tokens a provider rejected (`401`): the next read renews.
    pub(super) stale: Mutex<HashMap<AccountId, SecretText>>,
    /// When a `401` last counted for each account
    /// ([`super::access::REJECTION_INTERVAL`]).
    pub(super) rejected_at: Mutex<HashMap<AccountId, Timestamp>>,
}

/// The words of a provider that needs the person's own client: Papote ships none yet.
pub fn needs_own_client_words(provider: &Provider) -> String {
    let secret = if provider.client_auth == ClientAuth::SecretPost {
        " and its client secret"
    } else {
        ""
    };
    let name = provider.name;
    format!(
        "Papote does not ship its own {name} client yet: to connect a {name} account, register \
         an app with {name} and enter its client id{secret} in Settings › Connected accounts › \
         {name} › Advanced"
    )
}

fn missing_secret_words(provider: &Provider) -> String {
    let name = provider.name;
    format!(
        "{name} needs the client secret of your own client too: enter it in Settings › \
         Connected accounts › {name} › Advanced"
    )
}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Plain data: still usable after a panic while it was held.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The catalogue's entry of `id`.
pub(super) fn find_provider(id: &ProviderId) -> Result<&'static Provider, AccountError> {
    provider(id.as_str()).ok_or_else(|| AccountError::UnknownProvider(id.to_string()))
}

impl AccountService {
    /// The service over `ports`.
    pub fn new(ports: AccountPorts) -> Self {
        Self {
            ports,
            news: Mutex::new(None),
            turns: Mutex::default(),
            cache: Mutex::default(),
            stale: Mutex::default(),
            rejected_at: Mutex::default(),
        }
    }

    /// Tells `hook` of every change from now on (the server's topic and plugin notices).
    pub fn set_news(&self, hook: NewsHook) {
        *lock(&self.news) = Some(hook);
    }

    pub(super) fn announce(&self, news: AccountNews) {
        let hook = lock(&self.news).clone();
        if let Some(hook) = hook {
            hook(news);
        }
    }

    pub(super) fn changed(&self, account: &Account, status: Option<AccountStatus>) {
        self.announce(AccountNews::Changed {
            account: account.id.clone(),
            target: account.target(),
            status,
        });
    }

    /// `account`'s turn: held by a renewal, a save and a sign-out.
    pub(super) fn turn(&self, account: &AccountId) -> Arc<futures_util::lock::Mutex<()>> {
        lock(&self.turns)
            .entry(account.clone())
            .or_default()
            .clone()
    }

    /// Every provider of the catalogue, with the person's own client and whether an account can
    /// be connected.
    pub async fn providers(&self) -> Result<Vec<ProviderState>, AccountError> {
        let clients = self.ports.store.own_clients().await?;
        Ok(providers()
            .iter()
            .map(|p| {
                let own = clients
                    .iter()
                    .find(|c| c.provider.as_str() == p.id)
                    .cloned();
                ProviderState {
                    provider: p,
                    needs_own_client: client_problem(p, own.as_ref()),
                    own_client: own,
                }
            })
            .collect())
    }

    /// The client a sign-in of `provider` uses: the person's own, else Papote's;
    /// [`AccountError::NeedsOwnClient`] when there is neither, or the secret is missing.
    pub(super) async fn client_for(
        &self,
        provider: &'static Provider,
    ) -> Result<ClientCredentials, AccountError> {
        let own = self
            .ports
            .store
            .own_clients()
            .await?
            .into_iter()
            .find(|c| c.provider.as_str() == provider.id);
        if let Some(own) = own {
            let secret = if own.has_secret {
                let key = AccountSecret::ClientSecret(own.provider.clone());
                self.ports.secrets.get(&key).await?
            } else {
                None
            };
            if provider.client_auth == ClientAuth::SecretPost && secret.is_none() {
                return Err(AccountError::NeedsOwnClient(missing_secret_words(provider)));
            }
            return Ok(ClientCredentials {
                id: own.client_id,
                secret,
                which: ClientRef::Own,
            });
        }
        match provider.shipped_client {
            Some(shipped) => Ok(ClientCredentials {
                id: shipped.id.to_owned(),
                secret: shipped.secret.map(SecretText::new),
                which: ClientRef::Shipped,
            }),
            None => Err(AccountError::NeedsOwnClient(needs_own_client_words(
                provider,
            ))),
        }
    }

    /// Saves the person's own client of `provider` (Settings only: no agent or plugin reaches
    /// it). A secret changed needs the store unlocked. Clearing the secret of a provider that
    /// wants one turns the accounts connected with the person's client to *needs sign-in*. A
    /// secret saved but not sure to survive a power cut changes the client all the same, then
    /// answers [`AccountError::NotDurable`].
    pub async fn set_own_client(
        &self,
        provider: &ProviderId,
        client_id: &str,
        secret: SecretChange,
    ) -> Result<ProviderState, AccountError> {
        let entry = find_provider(provider)?;
        let client_id = client_id.trim();
        let visible = |t: &str| t.chars().all(|c| c.is_ascii_graphic());
        if client_id.is_empty() || client_id.len() > MAX_CLIENT_ID || !visible(client_id) {
            return Err(AccountError::Invalid(format!(
                "a client id is 1 to {MAX_CLIENT_ID} visible characters, with no space"
            )));
        }
        let before = self.own_client(provider).await?;
        let key = AccountSecret::ClientSecret(provider.clone());
        // A secret saved but not sure to survive a power cut is the client's all the same: its
        // row and the accounts it affects follow, then the doubt is answered.
        let mut unsure = None;
        let has_secret = match &secret {
            SecretChange::Keep => before.as_ref().is_some_and(|c| c.has_secret),
            SecretChange::Set(value) => {
                let v = value.expose();
                if v.is_empty() || v.len() > MAX_VALUE_BYTES || !visible(v) {
                    return Err(AccountError::Invalid(
                        "a client secret is visible characters, with no space".into(),
                    ));
                }
                unsure = saved(self.ports.secrets.put(&key, Some(value)).await)?;
                true
            }
            SecretChange::Clear => {
                unsure = saved(self.ports.secrets.put(&key, None).await)?;
                false
            }
        };
        let client = OwnClient {
            provider: provider.clone(),
            client_id: client_id.to_owned(),
            has_secret,
        };
        self.ports.store.put_own_client(&client).await?;
        if secret == SecretChange::Clear {
            self.client_gone(entry).await;
        }
        self.announce(AccountNews::ClientChanged {
            provider: provider.clone(),
        });
        let state = ProviderState {
            provider: entry,
            needs_own_client: client_problem(entry, Some(&client)),
            own_client: Some(client),
        };
        unsure.map_or(Ok(state), Err)
    }

    /// Forgets the person's own client of `provider`, and its secret. A removal saved but not
    /// sure to survive a power cut forgets the client all the same, then answers
    /// [`AccountError::NotDurable`].
    pub async fn clear_own_client(
        &self,
        provider: &ProviderId,
    ) -> Result<ProviderState, AccountError> {
        let entry = find_provider(provider)?;
        let key = AccountSecret::ClientSecret(provider.clone());
        let unsure = saved(self.ports.secrets.put(&key, None).await)?;
        self.ports.store.remove_own_client(provider).await?;
        self.client_gone(entry).await;
        self.announce(AccountNews::ClientChanged {
            provider: provider.clone(),
        });
        let state = ProviderState {
            provider: entry,
            needs_own_client: client_problem(entry, None),
            own_client: None,
        };
        unsure.map_or(Ok(state), Err)
    }

    async fn own_client(&self, provider: &ProviderId) -> Result<Option<OwnClient>, AccountError> {
        Ok(self
            .ports
            .store
            .own_clients()
            .await?
            .into_iter()
            .find(|c| c.provider == *provider))
    }

    /// The person's client secret of `provider` is gone: its accounts connected with their
    /// client cannot be renewed, if the provider wants a secret. Best effort.
    async fn client_gone(&self, provider: &'static Provider) {
        if provider.client_auth != ClientAuth::SecretPost {
            return;
        }
        let Ok(accounts) = self.ports.store.accounts().await else {
            return;
        };
        let words = format!(
            "your own {} client secret was removed: reconnect the account",
            provider.name
        );
        for account in accounts {
            if account.provider.as_str() == provider.id && account.client == ClientRef::Own {
                self.set_needs_sign_in(&account, &words).await;
            }
        }
    }

    /// Every account, by provider then key, its status as of now (*expires soon*, or *needs
    /// sign-in* once a token that cannot be renewed has expired). Readable while the store is
    /// locked: rows hold no secret.
    pub async fn accounts(&self) -> Result<Vec<Account>, AccountError> {
        let now = self.ports.clock.now();
        let accounts = self.ports.store.accounts().await?;
        Ok(accounts.into_iter().map(|a| as_of(a, now)).collect())
    }

    /// One account, its status as of now.
    pub async fn account(&self, id: &AccountId) -> Result<Account, AccountError> {
        let now = self.ports.clock.now();
        self.ports
            .store
            .account(id)
            .await?
            .map(|a| as_of(a, now))
            .ok_or_else(|| AccountError::NotFound(id.clone()))
    }

    /// Saves `account` as *needs sign-in* with `words` and forgets its cached token. Best
    /// effort: a failing store leaves the row as it was.
    pub(super) async fn set_needs_sign_in(&self, account: &Account, words: &str) {
        self.forget(&account.id);
        let mut row = account.clone();
        row.status = AccountStatus::NeedsSignIn;
        row.status_words = Some(words.to_owned());
        if self.ports.store.put_account(&row).await.is_ok() {
            self.changed(&row, Some(row.status));
        }
    }
}

/// Why a provider's account cannot be connected with `own` (the person's client) as it is.
fn client_problem(provider: &'static Provider, own: Option<&OwnClient>) -> Option<String> {
    match own {
        Some(c) if provider.client_auth == ClientAuth::SecretPost && !c.has_secret => {
            Some(missing_secret_words(provider))
        }
        Some(_) => None,
        None if provider.shipped_client.is_some() => None,
        None => Some(needs_own_client_words(provider)),
    }
}

/// `account` with its status as of `now`: a token that cannot be renewed says *expires soon*
/// before it expires and *needs sign-in* after.
fn as_of(mut account: Account, now: Timestamp) -> Account {
    let long_lived =
        provider(account.provider.as_str()).is_some_and(|p| p.refresh == RefreshKind::LongLived);
    let usable = matches!(
        account.status,
        AccountStatus::Ready | AccountStatus::MissingScopes
    );
    if let (true, true, Some(at)) = (long_lived, usable, account.expires_at) {
        if at.0 <= now.0 {
            account.status = AccountStatus::NeedsSignIn;
            account.status_words = Some("the sign-in has expired: reconnect the account".into());
        } else if at.0 - now.0 <= EXPIRES_SOON_DAYS * DAY_MS {
            let days = (at.0 - now.0 + DAY_MS - 1) / DAY_MS;
            account.status = AccountStatus::ExpiresSoon;
            account.status_words = Some(format!(
                "the sign-in expires in {days} day{}: reconnect to keep it",
                if days == 1 { "" } else { "s" }
            ));
        }
    }
    account
}
