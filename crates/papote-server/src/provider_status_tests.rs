// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::provider_admin::{AdminConfig, BuildError, Detector, ProviderFactory};
use papote_core::fakes::{FakeClock, ScriptedProvider};
use papote_core::plugin::provider_status::ProvidersStatusAnswer;
use papote_core::provider_list::{Decision, Detection, KeyCheck, ProviderState};
use papote_core::provider_pick::Picked;
use papote_core::providers::Providers;
use papote_core::secret_store::SecretText;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_store_sqlite::SqliteStore;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Finds OpenAI's variable unset and no key saved, and counts its runs.
#[derive(Default)]
struct Counting(AtomicUsize);

#[async_trait]
impl Detector for Counting {
    async fn detect(&self) -> Detection {
        self.0.fetch_add(1, Ordering::SeqCst);
        Detection {
            openai_key: KeyCheck::NONE,
            ..Detection::default()
        }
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

/// No `/usage` plan, ever.
struct NoUsage;

#[async_trait]
impl crate::claude_status::UsageReader for NoUsage {
    async fn read(&self, _: &std::path::Path) -> Option<papote_core::outside::PlanUsage> {
        None
    }
}

async fn admin() -> (Arc<ProviderAdmin>, Arc<Counting>) {
    let detector = Arc::new(Counting::default());
    let config = AdminConfig {
        force: None,
        debug_demo: false,
    };
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let clock = Arc::new(FakeClock::default());
    let (admin, _) =
        ProviderAdmin::start(config, detector.clone(), Arc::new(Scripted), store, clock)
            .await
            .unwrap();
    let admin = admin.with_secret_store(Arc::new(MemorySecretStore::new(true)));
    (Arc::new(admin), detector)
}

fn source_of(admin: Arc<ProviderAdmin>) -> ServerProvidersStatus {
    ServerProvidersStatus::new(Arc::new(PluginDetect::new(admin)))
}

#[tokio::test]
async fn the_rows_are_providers_list_and_never_hold_the_key_saved() {
    let (admin, detector) = admin().await;
    let key = SecretText::new("sk-proj-never-answered");
    admin.set_key("openai", Some(&key)).await.unwrap();
    let source = source_of(admin.clone());

    let view = source.list(false).await.unwrap();
    assert_eq!(view, admin.list().await, "the rows of providers.list");
    let answer = ProvidersStatusAnswer::of(view, "openai");
    let row = answer.provider.as_ref().unwrap();
    assert_eq!(row.state, ProviderState::Available);
    assert_eq!(row.key.as_ref().and_then(|k| k.check.saved), Some(true));
    let text = serde_json::to_string(&answer).unwrap();
    assert!(!text.contains("sk-proj"), "{text}");
    assert!(!text.contains("never-answered"), "{text}");
    assert_eq!(
        detector.0.load(Ordering::SeqCst),
        1,
        "only the start's Detect"
    );
}

#[tokio::test]
async fn refresh_runs_detect_at_most_once_per_interval() {
    let (admin, detector) = admin().await;
    let source = source_of(admin);
    let first = source.list(true).await.unwrap();
    assert_eq!(
        detector.0.load(Ordering::SeqCst),
        2,
        "the start's, then the refresh"
    );
    // A plugin asking again at once is answered what that Detect found.
    let again = source.list(true).await.unwrap();
    assert_eq!(detector.0.load(Ordering::SeqCst), 2);
    assert_eq!(first, again);
    // Without refresh, nothing runs.
    source.list(false).await.unwrap();
    assert_eq!(detector.0.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn claude_status_and_providers_status_share_one_detect_timer() {
    use papote_core::plugin::claude_status::ClaudeStatusSource;
    let (admin, detector) = admin().await;
    let detect = Arc::new(PluginDetect::new(admin));
    let rows = ServerProvidersStatus::new(detect.clone());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let claude =
        crate::claude_status::ServerClaudeStatus::with_reader(store, detect, Arc::new(NoUsage));
    rows.list(true).await.unwrap();
    assert_eq!(detector.0.load(Ordering::SeqCst), 2);
    claude.status(true).await.unwrap();
    assert_eq!(
        detector.0.load(Ordering::SeqCst),
        2,
        "claude.status's refresh within the interval runs nothing"
    );
}
