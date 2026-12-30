// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

//! The feed's core records round-trip through SQLite with their `kind`, `summary` and `data`,
//! and the new `activity.list` filters (interface, kind prefix, conversation, time) answer what
//! `ActivityFilter::matches` says.

use super::SqliteStore;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::activity_log::{ActivityEntry, ActivityFilter};
use papote_core::plugin::activity_store::ActivityStore;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use serde_json::json;

fn entry(
    number: u64,
    interface: ActivityInterface,
    kind: &str,
    conv: Option<&str>,
) -> ActivityEntry {
    let mut activity = Activity::one(
        WorkspaceSlug::parse("dev").unwrap(),
        PluginId::parse("git").unwrap(),
        interface,
        "target".to_owned(),
        ActivityOutcome::Allowed,
        0,
        None,
    );
    activity.kind = Some(kind.to_owned());
    activity.summary = Some("summary".to_owned());
    activity.data = Some(json!({ "n": number }));
    activity.conversation = conv.map(str::to_owned);
    ActivityEntry {
        number,
        at: Timestamp(number as i64 * 10),
        activity,
    }
}

#[tokio::test]
async fn filters_agree_with_the_reference_and_fields_round_trip() {
    let store = SqliteStore::open_in_memory().unwrap();
    let all = vec![
        entry(
            1,
            ActivityInterface::Event,
            "git.pull-request.merged",
            Some("c_1"),
        ),
        entry(2, ActivityInterface::Event, "git.push", None),
        entry(3, ActivityInterface::Tool, "tool.call", Some("c_1")),
        entry(4, ActivityInterface::User, "user.message", Some("c_2")),
    ];
    store.append_activity(&all).await.unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();

    let filters = [
        ActivityFilter {
            kind: Some("git.pull".to_owned()),
            ..Default::default()
        },
        ActivityFilter {
            interface: Some(ActivityInterface::Event),
            ..Default::default()
        },
        ActivityFilter {
            conversation: Some("c_1".to_owned()),
            ..Default::default()
        },
        ActivityFilter {
            since: Some(Timestamp(20)),
            until: Some(Timestamp(40)),
            ..Default::default()
        },
    ];
    for filter in filters {
        let mut expected: Vec<_> = all.iter().filter(|e| filter.matches(e)).cloned().collect();
        expected.reverse();
        let listed = store.list_activity(&dev, &filter).await.unwrap();
        assert_eq!(listed, expected, "{filter:?}");
        assert!(!listed.is_empty(), "{filter:?}");
    }

    let one = store
        .list_activity(
            &dev,
            &ActivityFilter {
                kind: Some("git.pull".to_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let a = &one[0].activity;
    assert_eq!(a.kind.as_deref(), Some("git.pull-request.merged"));
    assert_eq!(a.summary.as_deref(), Some("summary"));
    assert_eq!(a.data, Some(json!({ "n": 1 })));
}
