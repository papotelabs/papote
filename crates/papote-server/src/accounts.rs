//! The connected accounts as the server wires them (design: Connected accounts › 4, 7): the
//! core's [`AccountService`] over the SQLite rows, the secret store (owner `account`), the
//! providers' endpoints (`papote-accounts`) and the plugin gateway's grants; its
//! [`ConnectDesk`] over a loopback listener, its waits for the browser run on the runtime; and
//! the topic `accounts`, published again whole after each change the service announces; and the
//! plugin processes granted an account, told of its changes (`account.changed`). The plugin
//! host reads the accounts and their tokens through the same service (`Host::set_accounts`).
//!
//! **Publishing.** The service tells of a change synchronously, from inside its own work; the
//! snapshot is read on the runtime after it. Each change asks for one publication, numbered:
//! only the last asked is published, so a slow read of an older state never lands after a
//! newer one.

use crate::account_views::{AccountUse, AccountView, AccountsSnapshot, ProviderView};
use papote_core::accounts::{
    AccountError, AccountGrants, AccountNews, AccountOAuth, AccountPorts, AccountSecrets,
    AccountService, AccountStore, ConnectDesk,
};
use papote_core::ids::{AccountId, IdGen};
use papote_core::path;
use papote_core::plugin::PluginHost;
use papote_core::plugin::accounts::PluginAccountStatus;
use papote_core::plugin::gateway::PluginGateway;
use papote_core::store::Store;
use papote_core::time::Clock;
use papote_core::view::{EventSink, PatchOp, Topic};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// What the accounts are made of.
pub(crate) struct AccountParts {
    /// The rows.
    pub store: Arc<dyn AccountStore>,
    /// The secret service, as the accounts' secrets.
    pub secrets: Arc<dyn AccountSecrets>,
    /// The providers' endpoints.
    pub oauth: Arc<dyn AccountOAuth>,
    /// The plugin gateway, which removes an account's grants on sign-out.
    pub grants: Arc<dyn AccountGrants>,
    /// The person's store: which plugins are granted each account.
    pub records: Arc<dyn Store>,
    /// The plugin host, told of each account's change (`account.changed` to the processes
    /// granted it).
    pub plugins: Arc<dyn PluginHost>,
    /// Where `accounts` is published.
    pub sink: Arc<dyn EventSink>,
    /// The engine's clock.
    pub clock: Arc<dyn Clock>,
    /// New account ids.
    pub ids: Arc<dyn IdGen>,
}

/// What the `accounts.*` methods and the topic `accounts` act on.
pub struct ConnectedAccounts {
    /// The accounts, their clients, sign-out, and the one way to a token.
    pub service: Arc<AccountService>,
    /// The sign-ins through the browser.
    pub desk: ConnectDesk,
    records: Arc<dyn Store>,
    /// The plugin host: the names of the plugins granted an account.
    plugins: Arc<dyn PluginHost>,
    sink: Arc<dyn EventSink>,
    /// The number of the last publication asked.
    asked: AtomicU64,
    /// Held while one publication checks it is the last and publishes.
    publishing: Mutex<()>,
}

/// Wires the accounts over `parts`: every change the service announces publishes the topic.
pub(crate) fn wire_accounts(parts: AccountParts) -> Arc<ConnectedAccounts> {
    let service = Arc::new(AccountService::new(AccountPorts {
        store: parts.store,
        secrets: parts.secrets,
        oauth: parts.oauth.clone(),
        grants: parts.grants,
        clock: parts.clock,
        ids: parts.ids,
    }));
    let desk = ConnectDesk::new(
        Arc::new(papote_oauth::Loopback::new()),
        parts.oauth,
        service.clone(),
        crate::mcp_links::sign_in_spawn(),
    );
    let accounts = Arc::new(ConnectedAccounts {
        service: service.clone(),
        desk,
        records: parts.records,
        plugins: parts.plugins.clone(),
        sink: parts.sink,
        asked: AtomicU64::new(0),
        publishing: Mutex::new(()),
    });
    // Weak: the service holds the hook, and the accounts hold the service.
    let weak = Arc::downgrade(&accounts);
    let plugins = parts.plugins;
    service.set_news(Arc::new(move |news| {
        tell_plugins(plugins.as_ref(), &news);
        if let Some(accounts) = weak.upgrade() {
            accounts.publish_soon();
        }
    }));
    accounts
}

/// Publishes `accounts` again after each change of an account grant `gateway` records
/// (granted on a card or by an agent, removed on the plugin's page or from **Used by**), so
/// **Used by** follows the grants.
pub(crate) fn follow_grants(accounts: &Arc<ConnectedAccounts>, gateway: &PluginGateway) {
    // Weak: the engine's gateway outlives nothing the accounts need.
    let weak = Arc::downgrade(accounts);
    gateway.on_account_grants(Arc::new(move || {
        if let Some(accounts) = weak.upgrade() {
            accounts.publish_soon();
        }
    }));
}

/// Sends `account.changed` to the processes granted the account `news` is about. A sign-out
/// tells them before their grants go ([`AccountNews::SigningOut`]); its later
/// [`AccountNews::Changed`] finds no grant left, so each process is told once.
fn tell_plugins(plugins: &dyn PluginHost, news: &AccountNews) {
    match news {
        AccountNews::Changed { target, status, .. } => {
            plugins.account_changed(target, PluginAccountStatus::from(*status));
        }
        AccountNews::SigningOut { target, .. } => {
            plugins.account_changed(target, PluginAccountStatus::Missing);
        }
        AccountNews::ConnectEnded { .. } | AccountNews::ClientChanged { .. } => {}
    }
}

impl ConnectedAccounts {
    /// Every provider and every account as Settings shows them. Readable while the secret
    /// store is locked: rows and the catalogue only.
    pub async fn snapshot(&self) -> Result<AccountsSnapshot, AccountError> {
        let states = self.service.providers().await?;
        let accounts = self.service.accounts().await?;
        let mut uses = self.uses().await?;
        let connecting = self.desk.connecting();
        let providers = states
            .iter()
            .map(|state| {
                let id = state.provider.provider_id();
                let running = connecting.iter().any(|(p, _)| *p == id);
                let last = self.desk.last_outcome(&id);
                ProviderView::of(state, running, last.as_ref())
            })
            .collect();
        let accounts = accounts
            .into_iter()
            .map(|account| {
                let reconnecting = connecting
                    .iter()
                    .any(|(_, a)| a.as_ref() == Some(&account.id));
                let used_by = uses.remove(&account.target()).unwrap_or_default();
                AccountView::of(account, reconnecting, used_by)
            })
            .collect();
        Ok(AccountsSnapshot {
            providers,
            accounts,
        })
    }

    /// The provider `id` as Settings shows it.
    pub fn provider_view(&self, state: &papote_core::accounts::ProviderState) -> ProviderView {
        let id = state.provider.provider_id();
        let last = self.desk.last_outcome(&id);
        ProviderView::of(state, self.desk.is_running(&id), last.as_ref())
    }

    /// The plugins granted the account `id`, per workspace, read now.
    pub async fn grants(&self, id: &AccountId) -> Result<Vec<AccountUse>, AccountError> {
        let account = self.service.account(id).await?;
        Ok(self
            .uses()
            .await?
            .remove(&account.target())
            .unwrap_or_default())
    }

    /// Every account grant of every workspace, by the account's target (`<provider>/<key>`).
    async fn uses(&self) -> Result<HashMap<String, Vec<AccountUse>>, AccountError> {
        let store_error = |e: papote_core::store::StoreError| AccountError::Store(e.to_string());
        let mut uses: HashMap<String, Vec<AccountUse>> = HashMap::new();
        let found = self.plugins.found();
        for workspace in self.records.workspaces().await.map_err(store_error)? {
            let added = self.records.added_plugins(&workspace.slug).await;
            for grant in added.map_err(store_error)? {
                let plugin_name = found
                    .get(grant.plugin.as_str())
                    .map_or_else(|| grant.plugin.to_string(), |m| m.name.clone());
                for account in grant.account_grants() {
                    let Some((provider, Some(key))) = account.item.account_parts() else {
                        continue;
                    };
                    uses.entry(format!("{provider}/{key}"))
                        .or_default()
                        .push(AccountUse {
                            workspace: workspace.slug.clone(),
                            workspace_name: workspace.name.clone(),
                            plugin: grant.plugin.clone(),
                            plugin_name: plugin_name.clone(),
                            scopes: account.scopes,
                        });
                }
            }
        }
        Ok(uses)
    }

    /// Publishes the topic again, on the runtime (outside one, never in the server, nothing).
    /// Only the last publication asked is sent: see the module.
    pub fn publish_soon(self: &Arc<Self>) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let asked = self.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let accounts = self.clone();
        runtime.spawn(async move {
            // A snapshot that cannot be read publishes nothing; the next change will.
            let Ok(snapshot) = accounts.snapshot().await else {
                return;
            };
            let _turn = accounts
                .publishing
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if accounts.asked.load(Ordering::SeqCst) == asked {
                accounts.sink.publish(
                    &Topic::Accounts,
                    vec![
                        PatchOp::set(path!["providers"], &snapshot.providers),
                        PatchOp::set(path!["accounts"], &snapshot.accounts),
                    ],
                );
            }
        });
    }

    /// The `connectedAccounts` feature was turned off: every sign-in waiting for the browser
    /// ends, saving nothing. The accounts stay saved.
    pub fn stop_all(self: &Arc<Self>) {
        for (provider, _) in self.desk.connecting() {
            self.desk.stop(&provider);
        }
        self.publish_soon();
    }
}
