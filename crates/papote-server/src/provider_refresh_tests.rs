//! [`ProviderRefresh`] over a real [`ProviderAdmin`] whose detector is a stand-in: nothing is
//! asked of this computer (no Ollama, no key). Time is paused: the gap passes without waiting.

// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::provider_admin::{AdminConfig, BuildError, Detector, ProviderFactory};
use papote_core::fakes::{FakeClock, ScriptedProvider};
use papote_core::provider_list::{
    Decision, Detection, ProviderDefaultStore, ProviderState, ProvidersView,
};
use papote_core::providers::Providers;
use papote_store_sqlite::SqliteStore;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::{Semaphore, mpsc};

/// Finds what `models` holds for Ollama, one provider at a time; each check reads `models`,
/// says it started on `started`, then waits for a permit of `gate`.
struct StandIn {
    models: Mutex<Vec<String>>,
    whole: AtomicUsize,
    one: AtomicUsize,
    gate: Semaphore,
    started: mpsc::UnboundedSender<Picked>,
}

#[async_trait::async_trait]
impl Detector for StandIn {
    async fn detect(&self) -> Detection {
        self.whole.fetch_add(1, Ordering::SeqCst);
        Detection::default()
    }

    async fn detect_one(&self, provider: Picked) -> Option<Detection> {
        let models = self.models.lock().unwrap().clone();
        let _ = self.started.send(provider);
        self.gate.acquire().await.unwrap().forget();
        self.one.fetch_add(1, Ordering::SeqCst);
        Some(Detection {
            ollama: Some(models),
            ..Detection::default()
        })
    }
}

/// Makes one scripted provider for the default; refuses while `fail` is set.
struct Factory {
    fail: AtomicBool,
}

impl ProviderFactory for Factory {
    fn build(&self, decision: &Decision, _: &Detection) -> Result<Providers, BuildError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(BuildError("the stand-in refuses".into()));
        }
        let provider = Arc::new(ScriptedProvider::named(decision.default.id()));
        Ok(Providers::new(provider, "m"))
    }
}

struct Lab {
    refresh: ProviderRefresh,
    admin: Arc<ProviderAdmin>,
    detector: Arc<StandIn>,
    factory: Arc<Factory>,
    store: Arc<SqliteStore>,
    started: mpsc::UnboundedReceiver<Picked>,
    told: Arc<Mutex<Vec<ProvidersView>>>,
    /// One message per change applied, to wait on a check that no request waits for.
    applied: mpsc::UnboundedReceiver<()>,
}

/// An admin started with no Ollama and `saved` as the person's default, every change told.
async fn lab(saved: Option<&str>) -> Lab {
    let (tx, started) = mpsc::unbounded_channel();
    let detector = Arc::new(StandIn {
        models: Mutex::new(vec!["llama3.2:3b".into()]),
        whole: AtomicUsize::new(0),
        one: AtomicUsize::new(0),
        gate: Semaphore::new(0),
        started: tx,
    });
    let factory = Arc::new(Factory {
        fail: AtomicBool::new(false),
    });
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    store
        .set_provider_default(saved.map(str::to_owned))
        .await
        .unwrap();
    let config = AdminConfig {
        force: None,
        debug_demo: true,
    };
    let clock = Arc::new(FakeClock::default());
    let (admin, _) = ProviderAdmin::start(
        config,
        detector.clone(),
        factory.clone(),
        store.clone(),
        clock,
    )
    .await
    .unwrap();
    let admin = Arc::new(admin);
    let told: Arc<Mutex<Vec<ProvidersView>>> = Arc::default();
    let seen = told.clone();
    let (applied_tx, applied) = mpsc::unbounded_channel();
    admin.on_change(Arc::new(move |view| {
        seen.lock().unwrap().push(view.clone());
        let _ = applied_tx.send(());
    }));
    Lab {
        refresh: ProviderRefresh::new(admin.clone()),
        admin,
        detector,
        factory,
        store,
        started,
        told,
        applied,
    }
}

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn ollama_state(view: &ProvidersView) -> ProviderState {
    view.providers
        .iter()
        .find(|p| p.id == Picked::Ollama.id())
        .map(|p| p.state)
        .unwrap()
}

/// Lets the follow-up check run once it started, and waits until it is applied: it must not
/// start before `after` + the gap.
async fn follow_up_after(lab: &mut Lab, after: Instant) {
    assert_eq!(lab.started.recv().await, Some(Picked::Ollama));
    assert!(
        Instant::now() >= after + DETECT_GAP,
        "not before the gap ended"
    );
    lab.detector.gate.add_permits(1);
    assert_eq!(lab.applied.recv().await, Some(()));
}

#[tokio::test(start_paused = true)]
async fn the_check_runs_alone_and_every_window_gets_the_new_list() {
    let mut lab = lab(Some("demo")).await;
    assert_eq!(
        ollama_state(&lab.admin.list().await),
        ProviderState::NotConfigured
    );
    lab.detector.gate.add_permits(1);
    let done = lab.refresh.refresh(Picked::Ollama, soon()).await;
    assert_eq!(done, Ok(Refreshed::Done));
    assert_eq!(lab.started.recv().await, Some(Picked::Ollama));
    // Only Ollama was checked: the whole Detect ran once, at the start.
    assert_eq!(lab.detector.whole.load(Ordering::SeqCst), 1);
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 1);
    let listed = lab.admin.list().await;
    assert_eq!(ollama_state(&listed), ProviderState::Available);
    // Told once, with the list as it is now; the person's default neither changed nor written.
    assert_eq!(*lab.told.lock().unwrap(), std::slice::from_ref(&listed));
    assert_eq!(listed.saved_default.as_deref(), Some("demo"));
    assert_eq!(
        lab.store.provider_default().await.unwrap().as_deref(),
        Some("demo")
    );
    let default = listed.providers.iter().find(|p| p.is_default).unwrap();
    assert_eq!(
        default.id, "demo",
        "the saved default still runs new conversations"
    );
}

#[tokio::test(start_paused = true)]
async fn requests_while_a_check_runs_join_it_and_share_one_follow_up() {
    let mut lab = lab(None).await;
    let first = Instant::now();
    let asks = (0..5).map(|_| lab.refresh.refresh(Picked::Ollama, soon()));
    let all = futures_util::future::join_all(asks);
    let release = async {
        assert_eq!(lab.started.recv().await, Some(Picked::Ollama));
        lab.detector.gate.add_permits(1);
    };
    let (answers, ()) = tokio::join!(all, release);
    // The one that started it is done; the four that joined wait for the follow-up.
    assert_eq!(answers[0], Ok(Refreshed::Done));
    assert_eq!(answers[1..], vec![Ok(Refreshed::Pending); 4]);
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 1);
    assert_eq!(lab.applied.recv().await, Some(()));
    follow_up_after(&mut lab, first).await;
    assert_eq!(
        lab.detector.one.load(Ordering::SeqCst),
        2,
        "one follow-up for the four"
    );
    assert!(lab.started.try_recv().is_err(), "no third check");
    assert_eq!(lab.told.lock().unwrap().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_change_made_after_the_running_check_read_its_list_ends_up_in_the_list() {
    let mut lab = lab(None).await;
    let first = Instant::now();
    let asked = lab.refresh.refresh(Picked::Ollama, soon());
    let changed = async {
        // The running check has read the models: the one it found is deleted now, and the
        // plugin asks again while that check still runs.
        assert_eq!(lab.started.recv().await, Some(Picked::Ollama));
        *lab.detector.models.lock().unwrap() = Vec::new();
        let joined = lab.refresh.refresh(Picked::Ollama, soon());
        let release = async {
            tokio::task::yield_now().await;
            lab.detector.gate.add_permits(1);
        };
        tokio::join!(joined, release).0
    };
    let (asked, joined) = tokio::join!(asked, changed);
    assert_eq!(asked, Ok(Refreshed::Done));
    assert_eq!(joined, Ok(Refreshed::Pending), "its check is still to come");
    assert_eq!(lab.applied.recv().await, Some(()));
    assert_eq!(
        ollama_state(&lab.admin.list().await),
        ProviderState::Available,
        "the running check found the model still there"
    );
    follow_up_after(&mut lab, first).await;
    assert_eq!(
        ollama_state(&lab.admin.list().await),
        ProviderState::NotConfigured,
        "the deletion reached the list"
    );
    let told = lab.told.lock().unwrap();
    assert_eq!(told.len(), 2);
    assert_eq!(ollama_state(&told[1]), ProviderState::NotConfigured);
}

#[tokio::test(start_paused = true)]
async fn requests_sooner_than_the_gap_are_merged_into_one_check_at_its_end() {
    let mut lab = lab(None).await;
    lab.detector.gate.add_permits(1);
    assert_eq!(
        lab.refresh.refresh(Picked::Ollama, soon()).await,
        Ok(Refreshed::Done)
    );
    assert_eq!(lab.started.recv().await, Some(Picked::Ollama));
    assert_eq!(lab.applied.recv().await, Some(()));
    let first = Instant::now();
    // A model deleted right after: asked three times within the gap, none runs now.
    *lab.detector.models.lock().unwrap() = Vec::new();
    for _ in 0..3 {
        assert_eq!(
            lab.refresh.refresh(Picked::Ollama, soon()).await,
            Ok(Refreshed::Pending)
        );
    }
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 1);
    // One check starts when the gap ends, for all three.
    follow_up_after(&mut lab, first).await;
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 2);
    assert!(lab.started.try_recv().is_err(), "one check for the three");
    assert_eq!(
        ollama_state(&lab.admin.list().await),
        ProviderState::NotConfigured,
        "the deletion reached the list"
    );
    assert_eq!(lab.told.lock().unwrap().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_check_that_outlasts_the_wait_is_pending_and_still_applied() {
    let mut lab = lab(None).await;
    let first = Instant::now();
    let short = first + Duration::from_secs(2);
    assert_eq!(
        lab.refresh.refresh(Picked::Ollama, short).await,
        Ok(Refreshed::Pending)
    );
    assert_eq!(lab.started.recv().await, Some(Picked::Ollama));
    assert!(lab.told.lock().unwrap().is_empty());
    lab.detector.gate.add_permits(1);
    assert_eq!(
        lab.refresh.refresh(Picked::Ollama, soon()).await,
        Ok(Refreshed::Pending),
        "joins the same check, and one more follows"
    );
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 1);
    assert_eq!(lab.applied.recv().await, Some(()));
    follow_up_after(&mut lab, first).await;
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 2);
    assert_eq!(lab.told.lock().unwrap().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_check_that_cannot_be_applied_changes_nothing_and_says_why() {
    let mut lab = lab(None).await;
    let before = lab.admin.list().await;
    lab.factory.fail.store(true, Ordering::SeqCst);
    lab.detector.gate.add_permits(1);
    let failed = lab.refresh.refresh(Picked::Ollama, soon()).await;
    let why = failed.unwrap_err();
    assert!(
        why.contains("could not be applied") && why.contains("ollama"),
        "{why}"
    );
    assert_eq!(lab.started.recv().await, Some(Picked::Ollama));
    assert_eq!(lab.admin.list().await, before);
    assert!(lab.told.lock().unwrap().is_empty(), "nothing to tell");
    // The failure counts for the gap: asking again at once runs nothing now.
    assert_eq!(
        lab.refresh.refresh(Picked::Ollama, soon()).await,
        Ok(Refreshed::Pending)
    );
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn each_provider_has_its_own_gap() {
    let mut lab = lab(None).await;
    lab.detector.gate.add_permits(2);
    for provider in [Picked::Ollama, Picked::Mistral] {
        let done = lab.refresh.refresh(provider, soon()).await;
        assert_eq!(done, Ok(Refreshed::Done), "{provider}");
        assert_eq!(lab.started.recv().await, Some(provider));
    }
    assert_eq!(lab.detector.one.load(Ordering::SeqCst), 2);
}

/// A detector with no check apart: the whole Detect stands in for it.
struct WholeOnly(AtomicUsize);

#[async_trait::async_trait]
impl Detector for WholeOnly {
    async fn detect(&self) -> Detection {
        self.0.fetch_add(1, Ordering::SeqCst);
        Detection::default()
    }
}

#[tokio::test]
async fn a_detector_that_cannot_check_one_provider_runs_the_whole_detect() {
    let detector = Arc::new(WholeOnly(AtomicUsize::new(0)));
    let config = AdminConfig {
        force: None,
        debug_demo: true,
    };
    let (admin, _) = ProviderAdmin::start(
        config,
        detector.clone(),
        Arc::new(Factory {
            fail: AtomicBool::new(false),
        }),
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Arc::new(FakeClock::default()),
    )
    .await
    .unwrap();
    admin.detect_one(Picked::Ollama).await.unwrap();
    assert_eq!(detector.0.load(Ordering::SeqCst), 2);
}
