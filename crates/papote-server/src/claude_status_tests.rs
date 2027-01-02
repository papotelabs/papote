// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::provider_admin::{AdminConfig, BuildError, Detector, ProviderFactory};
use papote_core::conversation::Conversation;
use papote_core::fakes::{FakeClock, ScriptedProvider};
use papote_core::outside::{PlanUsage, PlanWindow};
use papote_core::provider_list::{ApiKeyFound, ClaudeCheck, Decision, Detection};
use papote_core::providers::Providers;
use papote_core::store::ChangeSet;
use papote_core::time::Timestamp;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const ULID: &str = "01HZX3K9Q4M7T2B8C5D6E7F8G9";

/// Finds a signed-in `claude` whose version is the number of runs so far.
#[derive(Default)]
struct Counting(AtomicUsize);

#[async_trait]
impl Detector for Counting {
    async fn detect(&self) -> Detection {
        let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
        Detection {
            claude: ClaudeCheck {
                path: Some(PathBuf::from("/bin/claude")),
                version: Some(format!("2.1.{n}")),
                sign_in: Some("claude.ai".into()),
                subscription: Some("max".into()),
                ..ClaudeCheck::default()
            },
            ..Detection::default()
        }
    }
}

struct OneProvider;

impl ProviderFactory for OneProvider {
    fn build(&self, decision: &Decision, _: &Detection) -> Result<Providers, BuildError> {
        let provider = Arc::new(ScriptedProvider::named(decision.default.id()));
        Ok(Providers::new(provider, "m"))
    }
}

/// A `/usage` that answers `plan` (or fails) and counts its runs.
#[derive(Default)]
struct FakeUsage {
    plan: std::sync::Mutex<Option<PlanUsage>>,
    runs: AtomicUsize,
}

#[async_trait]
impl UsageReader for FakeUsage {
    async fn read(&self, _: &Path) -> Option<PlanUsage> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        self.plan.lock().unwrap().clone()
    }
}

fn window(utilization: f64) -> PlanWindow {
    PlanWindow {
        utilization,
        resets_at: Some(5),
    }
}

fn usage_plan() -> PlanUsage {
    PlanUsage {
        status: "allowed".into(),
        limit_type: None,
        resets_at: None,
        five_hour: None,
        seven_day: Some(window(0.19)),
        seven_day_overage: None,
        models: None,
        using_overage: false,
        reported_at: None,
    }
}

async fn source(store: Arc<SqliteStore>) -> (ServerClaudeStatus, Arc<Counting>) {
    let (source, detector, _) = source_with(store, None).await;
    (source, detector)
}

async fn source_with(
    store: Arc<SqliteStore>,
    usage: Option<PlanUsage>,
) -> (ServerClaudeStatus, Arc<Counting>, Arc<FakeUsage>) {
    let reader = Arc::new(FakeUsage {
        plan: std::sync::Mutex::new(usage),
        ..FakeUsage::default()
    });
    let detector = Arc::new(Counting::default());
    let source = source_of(store, detector.clone(), reader.clone()).await;
    (source, detector, reader)
}

/// A source over `store`, finding `claude` with `detector` and reading `/usage` with `reader`.
async fn source_of(
    store: Arc<SqliteStore>,
    detector: Arc<dyn Detector>,
    reader: Arc<dyn UsageReader>,
) -> ServerClaudeStatus {
    let config = AdminConfig {
        force: None,
        debug_demo: false,
    };
    let clock = Arc::new(FakeClock::default());
    let (admin, _) = ProviderAdmin::start(
        config,
        detector,
        Arc::new(OneProvider),
        store.clone(),
        clock,
    )
    .await
    .unwrap();
    ServerClaudeStatus::with_reader(store, Arc::new(admin), reader)
}

fn conv(n: u8, updated: i64, plan_status: Option<&str>, reported_at: i64) -> Conversation {
    let mut v = json!({
        "id": format!("c_{}{n}", &ULID[..ULID.len() - 1]), "workspace": null, "title": "t",
        "state": "your-turn", "provider": "claude-code", "model": "m", "costMicros": 0,
        "createdAt": 1, "updatedAt": updated,
    });
    if let Some(status) = plan_status {
        v["outsideSession"] = json!({ "provider": "claude-code", "sessionId": "s", "plan": {
            "status": status, "limitType": null, "resetsAt": null, "fiveHour": null,
            "sevenDay": null, "usingOverage": false, "reportedAt": reported_at,
        }});
    }
    serde_json::from_value(v).unwrap()
}

async fn save(store: &SqliteStore, conversations: Vec<Conversation>) {
    let changes = ChangeSet {
        conversations,
        ..ChangeSet::default()
    };
    store.commit(changes).await.unwrap();
}

/// Lets every task that can run go on until none can (paused time moves only then): a reading
/// a request did not wait for ends before the next request.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

#[tokio::test(start_paused = true)]
async fn usage_is_read_once_per_period_and_filled_from_the_conversations() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let mut reported = conv(1, 10, Some("allowed"), 100);
    let outside = reported.outside_session.as_mut().unwrap();
    outside.plan.as_mut().unwrap().five_hour = Some(window(0.5));
    save(&store, vec![reported]).await;
    let (source, _, usage) = source_with(store, Some(usage_plan())).await;
    // A plan is reported: the first reading is not waited for.
    let first = source.status(false).await.unwrap();
    assert!(first.plan_pending);
    assert_eq!(first.plan.unwrap().seven_day, None, "the report meanwhile");
    settle().await;
    let plan = source.status(false).await.unwrap().plan.unwrap();
    assert_eq!(plan.seven_day, Some(window(0.19)), "from /usage");
    assert_eq!(plan.five_hour, Some(window(0.5)), "from the conversation");
    assert!(plan.reported_at.is_some_and(|t| t > Timestamp(1_000_000)));
    source.status(false).await.unwrap();
    assert_eq!(usage.runs.load(Ordering::SeqCst), 1, "cached");
    source.status(true).await.unwrap();
    settle().await;
    assert_eq!(usage.runs.load(Ordering::SeqCst), 2, "refresh reads again");
}

#[tokio::test(start_paused = true)]
async fn a_failed_usage_falls_back_to_the_conversations() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    save(&store, vec![conv(1, 10, Some("from-turn"), 100)]).await;
    let (source, _, usage) = source_with(store, None).await;
    let plan = source.status(false).await.unwrap().plan.unwrap();
    assert_eq!(plan.status, "from-turn");
    settle().await;
    let next = source.status(false).await.unwrap();
    assert!(!next.plan_pending, "the reading ended");
    assert_eq!(next.plan.unwrap().status, "from-turn");
    assert_eq!(usage.runs.load(Ordering::SeqCst), 1, "not retried at once");
}

#[tokio::test]
async fn before_any_turn_the_plan_is_null_and_the_cli_is_the_held_detection() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    save(&store, vec![conv(1, 10, None, 0)]).await;
    let (source, detector) = source(store).await;
    let status = source.status(false).await.unwrap();
    assert_eq!(status.plan, None);
    assert_eq!(status.cli.version.as_deref(), Some("2.1.1"));
    assert_eq!(status.cli.subscription.as_deref(), Some("max"));
    assert!(status.cli.detected_at.is_some_and(|t| t > Timestamp(0)));
    assert_eq!(
        detector.0.load(Ordering::SeqCst),
        1,
        "only the start's Detect"
    );
}

#[tokio::test]
async fn the_latest_plan_across_conversations_wins_and_a_deleted_one_is_skipped() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    save(
        &store,
        vec![
            conv(1, 10, Some("older"), 100),
            conv(2, 20, Some("latest"), 300),
            conv(3, 30, Some("deleted"), 900),
        ],
    )
    .await;
    let deleted = conv(3, 30, None, 0).id;
    store.mark_deleted(&deleted, Timestamp(40)).await.unwrap();
    let (source, _) = source(store).await;
    let status = source.status(false).await.unwrap();
    let plan = status.plan.clone().unwrap();
    assert_eq!(plan.status, "latest");
    assert_eq!(plan.reported_at, Some(Timestamp(300)));
    // The answer names no conversation.
    let text = serde_json::to_value(&status).unwrap();
    assert_eq!(text["plan"].get("id"), None::<&Value>);
}

#[tokio::test]
async fn refresh_runs_detect_and_answers_its_result() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let (source, detector) = source(store).await;
    let status = source.status(true).await.unwrap();
    assert_eq!(detector.0.load(Ordering::SeqCst), 2);
    assert_eq!(status.cli.version.as_deref(), Some("2.1.2"));
    // Without refresh nothing runs again.
    let status = source.status(false).await.unwrap();
    assert_eq!(detector.0.load(Ordering::SeqCst), 2);
    assert_eq!(status.cli.version.as_deref(), Some("2.1.2"));
}

#[tokio::test]
async fn anthropic_status_names_the_keys_place_and_runs_no_detect() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let (source, detector) = source(store).await;
    let status = source.anthropic_status().await.unwrap();
    assert_eq!(status.api_key, ApiKeyFound::Missing);
    assert_eq!(
        serde_json::to_value(status).unwrap(),
        json!({ "apiKey": "missing" })
    );
    assert_eq!(detector.0.load(Ordering::SeqCst), 1, "only the start's");
    // A source without the admin refuses it, as it does `claude.status`.
    let none = papote_core::plugin::claude_status::NoClaudeStatus;
    assert!(none.anthropic_status().await.is_err());
}

#[tokio::test]
async fn refreshes_close_together_run_claude_once() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let (source, detector, usage) = source_with(store, Some(usage_plan())).await;
    let source = Arc::new(source);
    let asked: Vec<_> = (0..5)
        .map(|_| {
            let source = source.clone();
            tokio::spawn(async move { source.status(true).await })
        })
        .collect();
    for one in asked {
        let status = one.await.unwrap().unwrap();
        assert_eq!(status.cli.version.as_deref(), Some("2.1.2"));
    }
    source.status(true).await.unwrap();
    // The start's Detect, then one for all six refreshes; `/usage` once.
    assert_eq!(detector.0.load(Ordering::SeqCst), 2);
    assert_eq!(usage.runs.load(Ordering::SeqCst), 1);
}

/// The whole call, a refresh's Detect included, stays under the handler limit of the plugin
/// host, which ends the plugin's call that asked.
#[test]
fn the_budget_leaves_room_under_the_host_handler_limit() {
    let handler = papote_plugin_host::Timeouts::default().handler;
    assert!(STATUS_BUDGET + Duration::from_secs(3) <= handler);
    let runner = Duration::from_millis(papote_core::plugin::sandbox::HANDLER_CALL_MS);
    assert!(STATUS_BUDGET + Duration::from_secs(3) <= runner);
}

#[path = "claude_status_pending_tests.rs"]
mod pending;
