//! The accounts' world over the fakes: a service, its ports, and helpers that connect an
//! account and set the person's own client.

use crate::accounts::fake::{
    FakeAccountGrants, FakeAccountOAuth, FakeAccountSecrets, FakeAccountStore,
};
use crate::accounts::{
    Account, AccountIdentity, AccountNews, AccountPorts, AccountSecrets, AccountService,
    ConnectRequest, Connected, ProviderId, SecretChange,
};
use crate::fakes::{CountingIds, FakeClock, RecordingSink, block_on};
use crate::oauth::{ClientAuth, OAuthTokens};
use crate::plugin::fake::FakePlugins;
use crate::secret_store::SecretText;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::service::SecretService;
use crate::time::{Clock, Timestamp};
use std::sync::{Arc, Mutex};

pub struct World {
    pub store: Arc<FakeAccountStore>,
    pub secrets: Arc<FakeAccountSecrets>,
    pub oauth: Arc<FakeAccountOAuth>,
    pub grants: Arc<FakeAccountGrants>,
    pub clock: Arc<FakeClock>,
    pub service: Arc<AccountService>,
    pub news: Arc<Mutex<Vec<AccountNews>>>,
}

pub fn world() -> World {
    let secrets = Arc::new(FakeAccountSecrets::default());
    build(secrets.clone(), secrets)
}

/// A world whose tokens and client secrets go through the real secret service into `store`
/// (`World::secrets` is then not the service's and stays empty).
pub fn world_over(store: Arc<MemorySecretStore>) -> World {
    let service = SecretService::new(
        store,
        Arc::new(FakePlugins::default()),
        Arc::new(RecordingSink::default()),
        Arc::new(FakeClock::default()),
    );
    build(Arc::new(service), Arc::default())
}

fn build(through: Arc<dyn AccountSecrets>, secrets: Arc<FakeAccountSecrets>) -> World {
    let store = Arc::new(FakeAccountStore::default());
    let oauth = Arc::new(FakeAccountOAuth::default());
    let grants = Arc::new(FakeAccountGrants::default());
    let clock = Arc::new(FakeClock::default());
    let service = Arc::new(AccountService::new(AccountPorts {
        store: store.clone(),
        secrets: through,
        oauth: oauth.clone(),
        grants: grants.clone(),
        clock: clock.clone(),
        ids: Arc::new(CountingIds::default()),
    }));
    let news = Arc::new(Mutex::new(Vec::new()));
    let heard = news.clone();
    service.set_news(Arc::new(move |n| {
        heard.lock().unwrap_or_else(|p| p.into_inner()).push(n)
    }));
    World {
        store,
        secrets,
        oauth,
        grants,
        clock,
        service,
        news,
    }
}

pub fn provider(id: &str) -> ProviderId {
    ProviderId::parse(id).unwrap()
}

/// Tokens as a provider gives them, expiring `expires_in_ms` from now.
pub fn tokens(w: &World, access: &str, refresh: Option<&str>, expires_in_ms: i64) -> OAuthTokens {
    OAuthTokens {
        access_token: SecretText::new(access),
        refresh_token: refresh.map(SecretText::new),
        expires_at: Some(Timestamp(w.clock.now().0 + expires_in_ms)),
        scopes: vec!["openid".into(), "email".into()],
        scopes_wanted: Vec::new(),
        issuer: String::new(),
        token_endpoint: "https://oauth2.googleapis.com/token".into(),
        client_id: "client-1".into(),
        resource: None,
        subject: None,
        client: None,
        client_auth: ClientAuth::SecretPost,
    }
}

pub fn identity(subject: &str, email: &str) -> AccountIdentity {
    AccountIdentity {
        subject: subject.into(),
        email: Some(email.into()),
        email_verified: true,
        name: Some("Me".into()),
    }
}

impl World {
    /// The person's own client of `provider`, with a secret.
    pub fn own_client(&self, provider_id: &str) {
        block_on(self.service.set_own_client(
            &provider(provider_id),
            "client-1",
            SecretChange::Set(SecretText::new("client-secret-1")),
        ))
        .unwrap();
    }

    /// Connects an account of `provider_id` as `subject`/`email` with `tokens`, through the
    /// service (no browser).
    pub fn connect(
        &self,
        provider_id: &str,
        scopes: &[&str],
        subject: &str,
        email: &str,
        tokens: OAuthTokens,
    ) -> Account {
        let request = ConnectRequest {
            provider: provider(provider_id),
            scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
            account: None,
        };
        let (_, pending) = block_on(
            self.service
                .prepare_connect(&request, "http://127.0.0.1:5000/callback"),
        )
        .unwrap();
        let connected = Connected {
            tokens,
            identity: identity(subject, email),
        };
        block_on(self.service.save_connected(&pending, connected))
            .unwrap()
            .account
    }

    pub fn news(&self) -> Vec<AccountNews> {
        self.news.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}
