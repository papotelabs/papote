use super::*;
use papote_core::fakes::{FakeClock, ScriptedProvider};
use papote_core::provider_list::{
    ApiKeyCheck, ApiKeyFound, ClaudeCheck, ProviderProblem, ProviderState,
};
use papote_store_sqlite::SqliteStore;
use std::path::PathBuf;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::AtomicUsize;
use tokio::sync::Notify;

/// Answers what it is told, counting the runs; when `gate` is set, each run waits on it.
#[derive(Default)]
struct FakeDetector {
    found: StdMutex<Detection>,
    runs: AtomicUsize,
    gate: Option<Arc<Notify>>,
}

impl FakeDetector {
    fn finds(&self, detection: Detection) {
        *self.found.lock().unwrap() = detection;
    }
}

#[async_trait::async_trait]
impl Detector for FakeDetector {
    async fn detect(&self) -> Detection {
        self.runs.fetch_add(1, Ordering::SeqCst);
        if let Some(gate) = &self.gate {
            gate.notified().await;
        }
        self.found.lock().unwrap().clone()
    }

    /// The key of what it is told; not counted as a run.
    async fn anthropic_key(&self) -> Option<ApiKeyFound> {
        Some(self.found.lock().unwrap().anthropic_key)
    }
}

#[tokio::test]
async fn a_key_saved_or_removed_is_offered_without_a_detect() {
    let detector = Arc::new(FakeDetector::default());
    detector.finds(claude());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let admin = admin(detector.clone(), None, store).await;
    let engine_set = admin.set();
    assert_eq!(ids(&engine_set), ["claude-code"]);

    // Nothing moved: nothing replaced.
    assert_eq!(
        admin.refresh_anthropic_key().await.unwrap(),
        (ApiKeyFound::Missing, false)
    );

    // A key saved: Anthropic is offered, and the default again (it comes first).
    detector.finds(Detection {
        anthropic_key: ApiKeyFound::Stored,
        ..claude()
    });
    assert_eq!(
        admin.refresh_anthropic_key().await.unwrap(),
        (ApiKeyFound::Stored, true)
    );
    assert_eq!(ids(&engine_set), ["anthropic", "claude-code"]);
    let listed = admin.list().await;
    assert_eq!(listed.providers[0].id, "anthropic");
    assert_eq!(listed.providers[0].state, ProviderState::Available);
    assert_eq!(detector.runs.load(Ordering::SeqCst), 1, "no Detect ran");

    // Removed: gone again, `claude` as the last Detect found it.
    detector.finds(claude());
    assert_eq!(
        admin.refresh_anthropic_key().await.unwrap(),
        (ApiKeyFound::Missing, true)
    );
    assert_eq!(ids(&engine_set), ["claude-code"]);
}

#[tokio::test]
async fn a_detector_that_cannot_check_the_key_apart_keeps_the_detection() {
    let fixed = ProviderAdmin::fixed(
        Providers::new(Arc::new(ScriptedProvider::named("demo")), "m"),
        Arc::new(FakeClock::default()),
    )
    .await
    .unwrap();
    assert_eq!(
        fixed.refresh_anthropic_key().await.unwrap(),
        (ApiKeyFound::Missing, false)
    );
}

/// One scripted provider per offered id.
struct FakeFactory;

impl ProviderFactory for FakeFactory {
    fn build(&self, decision: &Decision, _: &Detection) -> Result<Providers, BuildError> {
        let make = |p: Picked| Arc::new(ScriptedProvider::named(p.id()));
        let mut set = Providers::new(make(decision.default), "m").with_reason(&decision.reason);
        for p in &decision.offered {
            set = set.with(make(*p), "m");
        }
        Ok(set)
    }

    fn unoffered_models(&self, provider: Picked, _: &Detection) -> Vec<ModelOption> {
        match provider {
            Picked::Anthropic => vec![ModelOption::new("claude-built-in", "Built in")],
            _ => Vec::new(),
        }
    }
}

#[tokio::test]
async fn a_refused_key_leaves_anthropic_out_of_the_set_but_on_the_page_with_its_models() {
    let detector = Arc::new(FakeDetector::default());
    let refused = Detection {
        anthropic_key: ApiKeyFound::Stored,
        anthropic_check: ApiKeyCheck::Refused("invalid x-api-key".into()),
        ..claude()
    };
    detector.finds(refused.clone());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let admin = admin(detector.clone(), None, store).await;
    assert_eq!(ids(&admin.set()), ["claude-code"], "not offered");
    let listed = admin.list().await;
    let row = listed
        .providers
        .iter()
        .find(|r| r.id == "anthropic")
        .unwrap();
    assert_eq!(row.state, ProviderState::NotConfigured);
    assert_eq!(row.problem, Some(ProviderProblem::BadKey));
    assert!(row.detail.contains("refused the key: invalid x-api-key"));
    let models: Vec<_> = row.models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        models,
        ["claude-built-in"],
        "the built-in list, with no key accepted"
    );
    assert!(admin.set_default(Some("anthropic")).await.is_err());

    // The key moved: the API has not been asked about the new place, so it is usable again.
    detector.finds(Detection {
        anthropic_key: ApiKeyFound::Env,
        ..refused
    });
    assert_eq!(
        admin.refresh_anthropic_key().await.unwrap(),
        (ApiKeyFound::Env, true)
    );
    assert_eq!(ids(&admin.set()), ["anthropic", "claude-code"]);
}

#[tokio::test]
async fn a_refused_key_replaced_in_the_same_place_is_asked_about_again() {
    let detector = Arc::new(FakeDetector::default());
    detector.finds(Detection {
        anthropic_key: ApiKeyFound::Stored,
        anthropic_check: ApiKeyCheck::Refused("invalid x-api-key".into()),
        ..claude()
    });
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let admin = admin(detector.clone(), None, store).await;
    assert_eq!(ids(&admin.set()), ["claude-code"], "refused: not offered");

    // A status poll finds the place unchanged: the refusal stands.
    assert_eq!(
        admin.refresh_anthropic_key().await.unwrap(),
        (ApiKeyFound::Stored, false)
    );
    assert_eq!(ids(&admin.set()), ["claude-code"]);

    // The key was replaced and still is `Stored`: the old refusal says nothing of the new key.
    assert_eq!(
        admin
            .refresh_anthropic_key_after_secret_change()
            .await
            .unwrap(),
        (ApiKeyFound::Stored, true)
    );
    assert_eq!(ids(&admin.set()), ["anthropic", "claude-code"]);
    // Nothing left to forget: a second change moves nothing.
    assert_eq!(
        admin
            .refresh_anthropic_key_after_secret_change()
            .await
            .unwrap(),
        (ApiKeyFound::Stored, false)
    );
}

fn claude() -> Detection {
    Detection {
        claude: ClaudeCheck {
            path: Some(PathBuf::from("/bin/claude")),
            version: Some("2.1.319".into()),
            sign_in: Some("claude.ai".into()),
            problem: None,
            ..ClaudeCheck::default()
        },
        ..Detection::default()
    }
}

fn claude_and_key() -> Detection {
    Detection {
        anthropic_key: ApiKeyFound::Env,
        ..claude()
    }
}

async fn admin(
    detector: Arc<FakeDetector>,
    force: Option<Force>,
    store: Arc<SqliteStore>,
) -> ProviderAdmin {
    let config = AdminConfig {
        force,
        debug_demo: false,
    };
    let clock = Arc::new(FakeClock::default());
    ProviderAdmin::start(config, detector, Arc::new(FakeFactory), store, clock)
        .await
        .unwrap()
        .0
}

fn ids(set: &ProviderSet) -> Vec<String> {
    set.options().into_iter().map(|o| o.id).collect()
}

#[tokio::test]
async fn detect_replaces_the_engines_set_live() {
    let detector = Arc::new(FakeDetector::default());
    detector.finds(claude());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let admin = admin(detector.clone(), None, store).await;
    let engine_set = admin.set();
    assert_eq!(ids(&engine_set), ["claude-code"]);
    let listed = admin.list().await;
    assert_eq!(listed.providers[0].id, "claude-code");
    assert!(listed.detected_at.is_some());
    assert_eq!(detector.runs.load(Ordering::SeqCst), 1, "list runs nothing");

    detector.finds(claude_and_key());
    let view = admin.detect().await.unwrap();
    assert_eq!(ids(&engine_set), ["anthropic", "claude-code"]);
    assert_eq!(view.providers[0].id, "anthropic");
    assert_eq!(
        view.providers[0].models,
        engine_set.options()[0].models,
        "the chip's models"
    );

    detector.finds(Detection::default());
    admin.detect().await.unwrap();
    assert_eq!(ids(&engine_set), ["demo"], "what is gone is dropped");
}

#[tokio::test]
async fn the_saved_default_applies_when_available_and_survives_its_absence() {
    let detector = Arc::new(FakeDetector::default());
    detector.finds(claude_and_key());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let admin = admin(detector.clone(), None, store.clone()).await;
    let view = admin.set_default(Some("claude-code")).await.unwrap();
    assert_eq!(view.saved_default.as_deref(), Some("claude-code"));
    assert_eq!(ids(&admin.set()), ["claude-code", "anthropic"]);

    detector.finds(Detection {
        anthropic_key: ApiKeyFound::Stored,
        ..Detection::default()
    });
    let view = admin.detect().await.unwrap();
    assert_eq!(view.providers[0].id, "anthropic", "claude is gone");
    assert_eq!(view.saved_default.as_deref(), Some("claude-code"), "kept");
    detector.finds(claude_and_key());
    assert_eq!(admin.detect().await.unwrap().providers[0].id, "claude-code");

    // Saved per computer: a new start reads it back.
    let again = self::admin(detector, None, store).await;
    assert_eq!(ids(&again.set())[0], "claude-code");
    let view = again.set_default(None).await.unwrap();
    assert_eq!(view.saved_default, None);
    assert_eq!(view.providers[0].id, "anthropic", "automatic again");
}

#[tokio::test]
async fn set_default_refuses_unknown_unavailable_and_forced() {
    let detector = Arc::new(FakeDetector::default());
    detector.finds(claude());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let admin = admin(detector.clone(), None, store.clone()).await;
    for bad in ["llama", "ollama", "openai", "anthropic", "demo"] {
        let err = admin.set_default(Some(bad)).await.unwrap_err();
        assert!(matches!(err, AdminError::Refused(_)), "{bad}: {err}");
    }
    assert_eq!(admin.list().await.saved_default, None, "nothing saved");

    let force = force_of(None, None, Some("demo")).unwrap();
    let forced = self::admin(detector, force, store).await;
    let err = forced.set_default(Some("claude-code")).await.unwrap_err();
    assert!(err.to_string().contains("PAPOTE_PROVIDER"), "{err}");
    let view = forced.list().await;
    assert_eq!(view.forced_by, Some(ForcedBy::PapoteProvider));
    assert_eq!(view.providers[0].id, "demo");
}

#[tokio::test]
async fn a_second_detect_joins_the_one_running() {
    let gate = Arc::new(Notify::new());
    let detector = Arc::new(FakeDetector {
        gate: Some(gate.clone()),
        ..FakeDetector::default()
    });
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let starting = admin(detector.clone(), None, store);
    gate.notify_one();
    let admin = Arc::new(starting.await);
    let first = tokio::spawn({
        let admin = admin.clone();
        async move { admin.detect().await }
    });
    while detector.runs.load(Ordering::SeqCst) < 2 {
        tokio::task::yield_now().await;
    }
    // The first holds the checks; the second starts now and waits for it.
    let second = tokio::spawn({
        let admin = admin.clone();
        async move { admin.detect().await }
    });
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    gate.notify_one();
    let within = |task| tokio::time::timeout(std::time::Duration::from_secs(5), task);
    let a = within(first).await.unwrap().unwrap().unwrap();
    let b = within(second).await.unwrap().unwrap().unwrap();
    assert_eq!(a, b);
    assert_eq!(
        detector.runs.load(Ordering::SeqCst),
        2,
        "the start and one Detect"
    );
}

#[test]
fn the_force_names_the_variable_when_the_app_passed_it_on() {
    let by = |flag, var| force_of(flag, None, var).unwrap().map(|f| f.by);
    assert_eq!(
        by(Some(Picked::Demo), Some("demo")),
        Some(ForcedBy::PapoteProvider)
    );
    assert_eq!(by(Some(Picked::Demo), None), Some(ForcedBy::ProviderFlag));
    assert_eq!(
        by(Some(Picked::Demo), Some("anthropic")),
        Some(ForcedBy::ProviderFlag),
        "the flag wins"
    );
    assert_eq!(
        by(None, Some("claude-code")),
        Some(ForcedBy::PapoteProvider)
    );
    assert_eq!(by(None, Some(" ")), None);
    assert_eq!(by(None, Some("openai")), Some(ForcedBy::PapoteProvider));
    assert_eq!(
        by(None, Some("ollama")),
        Some(ForcedBy::PapoteProvider),
        "Ollama can be forced"
    );
    assert!(force_of(None, None, Some("llama")).is_err());
}

/// [`FakeFactory`], except that it cannot make `refused` as the default.
struct RefusingFactory(Picked);

impl ProviderFactory for RefusingFactory {
    fn build(&self, decision: &Decision, detection: &Detection) -> Result<Providers, BuildError> {
        if decision.default == self.0 {
            return Err(BuildError(format!("{} cannot be made", self.0.id())));
        }
        FakeFactory.build(decision, detection)
    }
}

async fn refusing(detector: Arc<FakeDetector>, store: Arc<SqliteStore>) -> ProviderAdmin {
    let config = AdminConfig {
        force: None,
        debug_demo: false,
    };
    let factory = Arc::new(RefusingFactory(Picked::ClaudeCode));
    let clock = Arc::new(FakeClock::default());
    ProviderAdmin::start(config, detector, factory, store, clock)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn a_default_that_cannot_be_made_is_neither_saved_nor_applied() {
    let detector = Arc::new(FakeDetector::default());
    detector.finds(claude_and_key());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let admin = refusing(detector, store.clone()).await;
    let err = admin.set_default(Some("claude-code")).await.unwrap_err();
    assert!(matches!(err, AdminError::Build(_)), "{err:?}");
    assert_eq!(
        store.provider_default().await.unwrap(),
        None,
        "saved anyway"
    );
    assert_eq!(admin.list().await.providers[0].id, "anthropic");
    assert_eq!(ids(&admin.set())[0], "anthropic");
}

#[tokio::test]
async fn a_saved_default_that_cannot_be_made_does_not_stop_the_start() {
    let detector = Arc::new(FakeDetector::default());
    detector.finds(claude_and_key());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    store
        .set_provider_default(Some("claude-code".into()))
        .await
        .unwrap();
    let admin = refusing(detector, store.clone()).await;
    assert_eq!(ids(&admin.set())[0], "anthropic", "automatic instead");
    assert_eq!(
        store.provider_default().await.unwrap().as_deref(),
        Some("claude-code"),
        "the person's choice is kept"
    );
}
