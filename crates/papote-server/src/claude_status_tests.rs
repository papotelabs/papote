// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::provider_admin::{AdminConfig, BuildError, Detector, ProviderFactory};
use papote_core::conversation::Conversation;
use papote_core::fakes::{FakeClock, ScriptedProvider};
use papote_core::provider_list::{ClaudeCheck, Decision, Detection};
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

async fn source(store: Arc<SqliteStore>) -> (ServerClaudeStatus, Arc<Counting>) {
    let detector = Arc::new(Counting::default());
    let config = AdminConfig {
        force: None,
        debug_demo: false,
    };
    let clock = Arc::new(FakeClock::default());
    let (admin, _) = ProviderAdmin::start(
        config,
        detector.clone(),
        Arc::new(OneProvider),
        store.clone(),
        clock,
    )
    .await
    .unwrap();
    (ServerClaudeStatus::new(store, Arc::new(admin)), detector)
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
