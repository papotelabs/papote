// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

//! A model request's figures (tokens, cost, purpose) round-trip through the Activity log's
//! SQLite store, and come back in `activity.list` for the plugin `papote`.

use super::SqliteStore;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::activity_log::{ActivityEntry, ActivityFilter};
use papote_core::plugin::activity_model::{ModelPurpose, ModelUse};
use papote_core::plugin::activity_store::ActivityStore;
use papote_core::provider::Usage;
use papote_core::time::Timestamp;

fn model_entry(number: u64, failure: Option<&str>) -> ActivityEntry {
    let used = ModelUse {
        provider: "anthropic".to_owned(),
        model: "claude-x".to_owned(),
        conversation: "c_1".to_owned(),
        purpose: ModelPurpose::Compaction,
        usage: Usage {
            input_tokens: 1_200,
            output_tokens: 340,
            cache_read_tokens: 50,
            cache_write_tokens: 6,
        },
        cost_micros: 4_321,
    };
    let workspace = WorkspaceSlug::parse("dev").unwrap();
    ActivityEntry {
        number,
        at: Timestamp(number as i64 * 10),
        activity: Activity::model_request(workspace, used, failure.map(str::to_owned)),
    }
}

#[tokio::test]
async fn model_figures_survive_a_reopen_and_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let (ok, failed) = (model_entry(1, None), model_entry(2, Some("rate limited")));
    {
        let store = SqliteStore::open(&path).unwrap();
        store
            .append_activity(&[ok.clone(), failed.clone()])
            .await
            .unwrap();
    }
    let store = SqliteStore::open(&path).unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let filter = ActivityFilter {
        plugin: Some("papote".to_owned()),
        ..Default::default()
    };
    let listed = store.list_activity(&dev, &filter).await.unwrap();
    assert_eq!(listed, vec![failed, ok]);
    let first = &listed[1].activity;
    assert_eq!(first.interface, ActivityInterface::Model);
    assert_eq!(first.outcome, ActivityOutcome::Allowed);
    assert_eq!(first.input_tokens, Some(1_200));
    assert_eq!(first.output_tokens, Some(340));
    assert_eq!(first.cache_read_tokens, Some(50));
    assert_eq!(first.cache_write_tokens, Some(6));
    assert_eq!(first.cost_micros, Some(4_321));
    assert_eq!(first.purpose, Some(ModelPurpose::Compaction));
    assert_eq!(first.conversation.as_deref(), Some("c_1"));
    assert_eq!(listed[0].activity.outcome, ActivityOutcome::Failed);
}
