//! A key saved or removed through the secret service reaches the provider list on its own.

use super::*;
use crate::provider_admin::{AdminConfig, BuildError, Detector, ProviderFactory};
use papote_core::fakes::{FakeClock, RecordingSink, ScriptedProvider};
use papote_core::plugin::added::Found;
use papote_core::plugin::fake::FakePlugins;
use papote_core::plugin::manifest::parse;
use papote_core::provider_list::{ApiKeyFound, Decision, Detection};
use papote_core::provider_pick::Picked;
use papote_core::providers::Providers;
use papote_core::secret_store::SecretText;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::secret_store::service::SecretService;
use papote_provider_anthropic::KeySource;
use papote_store_sqlite::SqliteStore;
use serde_json::json;
use std::time::Duration;

/// Reads the key's place from the store, as the real detector does; nothing else is found.
struct StoreDetector(Arc<MemorySecretStore>);

#[async_trait::async_trait]
impl Detector for StoreDetector {
    async fn detect(&self) -> Detection {
        Detection {
            anthropic_key: self.anthropic_key().await.unwrap_or_default(),
            ..Detection::default()
        }
    }

    async fn anthropic_key(&self) -> Option<ApiKeyFound> {
        Some(KeySource::new(Some(self.0.clone()), None).found().await)
    }
}

/// One scripted provider per offered id.
struct Scripted;

impl ProviderFactory for Scripted {
    fn build(&self, decision: &Decision, _: &Detection) -> Result<Providers, BuildError> {
        let make = |p: Picked| Arc::new(ScriptedProvider::named(p.id()));
        let mut set = Providers::new(make(decision.default), "m");
        for p in &decision.offered {
            set = set.with(make(*p), "m");
        }
        Ok(set)
    }
}

fn anthropic_plugin() -> Arc<FakePlugins> {
    let plugins = Arc::new(FakePlugins::default());
    let manifest = json!({
        "id": "anthropic", "name": "Anthropic", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "apiKey", "label": "API key", "description": "The Anthropic API key." }
        ] }
    });
    plugins.set_found(Found {
        valid: vec![parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
    plugins
}

/// Waits, a few seconds at most, until the first provider offered is `id`.
async fn offered_first(admin: &ProviderAdmin, id: &str) {
    let waited = tokio::time::timeout(Duration::from_secs(5), async {
        while admin.list().await.providers[0].id != id {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "{id} never came first");
}

#[tokio::test]
async fn saving_and_removing_the_key_re_runs_the_anthropic_detection() {
    let store = Arc::new(MemorySecretStore::new(true));
    let config = AdminConfig {
        force: None,
        debug_demo: false,
    };
    let (admin, _) = ProviderAdmin::start(
        config,
        Arc::new(StoreDetector(store.clone())),
        Arc::new(Scripted),
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Arc::new(FakeClock::default()),
    )
    .await
    .unwrap();
    let admin = Arc::new(admin);
    assert_eq!(admin.list().await.providers[0].id, "demo");

    let watch = Arc::new(AnthropicKeyWatch::new(admin.clone()));
    let service = SecretService::new(
        store,
        anthropic_plugin(),
        Arc::new(RecordingSink::default()),
        Arc::new(FakeClock::default()),
    )
    .with_watcher(watch);

    let key = SecretText::new("test-key-not-real");
    service.set("anthropic", "apiKey", &key).await.unwrap();
    offered_first(&admin, "anthropic").await;
    assert_eq!(
        admin.set().options()[0].id,
        "anthropic",
        "the engine's set too"
    );

    service.clear("anthropic", "apiKey").await.unwrap();
    offered_first(&admin, "demo").await;
}
