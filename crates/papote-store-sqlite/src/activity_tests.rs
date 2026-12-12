// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

//! The Activity log in SQLite: kept across a reopen, numbering that survives pruning, retention
//! by age and by count, and `activity.list`'s filters and paging.

use super::SqliteStore;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome, FileAccess};
use papote_core::plugin::activity_log::{ActivityEntry, ActivityFilter, MAX_LIST};
use papote_core::plugin::activity_store::ActivityStore;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).unwrap()
}

fn entry(workspace: &str, number: u64, at: i64, plugin: &str, o: ActivityOutcome) -> ActivityEntry {
    let mut activity = Activity::one(
        ws(workspace),
        PluginId::parse(plugin).unwrap(),
        ActivityInterface::Filesystem,
        format!("C:\\proj\\{number}"),
        o,
        12,
        None,
    );
    activity.access = Some(FileAccess::Write);
    activity.count = 3;
    ActivityEntry {
        number,
        at: Timestamp(at),
        activity,
    }
}

fn allowed(workspace: &str, number: u64, at: i64) -> ActivityEntry {
    entry(workspace, number, at, "git", ActivityOutcome::Allowed)
}

async fn numbers(store: &SqliteStore, workspace: &str, filter: ActivityFilter) -> Vec<u64> {
    store
        .list_activity(&ws(workspace), &filter)
        .await
        .unwrap()
        .iter()
        .map(|e| e.number)
        .collect()
}

#[tokio::test]
async fn entries_and_last_numbers_survive_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let first = entry("dev", 1, 100, "git", ActivityOutcome::Refused);
    {
        let store = SqliteStore::open(&path).unwrap();
        store
            .append_activity(&[
                first.clone(),
                allowed("dev", 2, 101),
                allowed("ops", 1, 102),
            ])
            .await
            .unwrap();
    }
    let store = SqliteStore::open(&path).unwrap();
    let last = store.activity_last_numbers().await.unwrap();
    assert_eq!(last.get(&ws("dev")), Some(&2));
    assert_eq!(last.get(&ws("ops")), Some(&1));
    let listed = store
        .list_activity(&ws("dev"), &ActivityFilter::default())
        .await
        .unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1], first, "read back whole");
}

#[tokio::test]
async fn the_last_number_never_goes_down_and_outlives_its_entries() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .append_activity(&[allowed("dev", 5, 100)])
        .await
        .unwrap();
    // An older batch written late does not lower it.
    store
        .append_activity(&[allowed("dev", 3, 99)])
        .await
        .unwrap();
    assert_eq!(store.activity_last_numbers().await.unwrap()[&ws("dev")], 5);
    let gone = store
        .prune_activity(&ws("dev"), Timestamp(1_000), 10)
        .await
        .unwrap();
    assert_eq!(gone, 2);
    assert!(
        numbers(&store, "dev", ActivityFilter::default())
            .await
            .is_empty()
    );
    assert_eq!(store.activity_last_numbers().await.unwrap()[&ws("dev")], 5);
}

#[tokio::test]
async fn pruning_by_age_and_by_count_takes_the_oldest_of_one_workspace() {
    let store = SqliteStore::open_in_memory().unwrap();
    let batch: Vec<ActivityEntry> = (1..=10).map(|n| allowed("dev", n, n as i64 * 10)).collect();
    store.append_activity(&batch).await.unwrap();
    store
        .append_activity(&[allowed("ops", 1, 0)])
        .await
        .unwrap();

    // Before 35: 1, 2 and 3 go (dated 10, 20, 30).
    let gone = store
        .prune_activity(&ws("dev"), Timestamp(35), 100)
        .await
        .unwrap();
    assert_eq!(gone, 3);
    // Keep 4: 4, 5 and 6 go too.
    let gone = store
        .prune_activity(&ws("dev"), Timestamp(0), 4)
        .await
        .unwrap();
    assert_eq!(gone, 3);
    assert_eq!(
        numbers(&store, "dev", ActivityFilter::default()).await,
        vec![10, 9, 8, 7]
    );
    // Nothing more to go, and the other workspace is untouched.
    let gone = store
        .prune_activity(&ws("dev"), Timestamp(0), 4)
        .await
        .unwrap();
    assert_eq!(gone, 0);
    assert_eq!(
        numbers(&store, "ops", ActivityFilter::default()).await,
        vec![1]
    );
}

#[tokio::test]
async fn list_filters_and_pages_newest_first() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .append_activity(&[
            entry("dev", 1, 1, "git", ActivityOutcome::Allowed),
            entry("dev", 2, 2, "web", ActivityOutcome::Refused),
            entry("dev", 3, 3, "git", ActivityOutcome::Refused),
            entry("dev", 4, 4, "git", ActivityOutcome::Allowed),
            entry("dev", 5, 5, "git", ActivityOutcome::Failed),
            entry("ops", 1, 6, "git", ActivityOutcome::Allowed),
        ])
        .await
        .unwrap();
    assert_eq!(
        numbers(&store, "dev", ActivityFilter::default()).await,
        vec![5, 4, 3, 2, 1]
    );
    let git = ActivityFilter {
        plugin: Some("git".into()),
        ..Default::default()
    };
    assert_eq!(numbers(&store, "dev", git.clone()).await, vec![5, 4, 3, 1]);
    let refused = ActivityFilter {
        outcome: Some(ActivityOutcome::Refused),
        ..Default::default()
    };
    assert_eq!(numbers(&store, "dev", refused).await, vec![3, 2]);
    // Pages: two at a time, each from below the oldest shown.
    let page = |before| ActivityFilter {
        before,
        limit: Some(2),
        ..git.clone()
    };
    assert_eq!(numbers(&store, "dev", page(None)).await, vec![5, 4]);
    assert_eq!(numbers(&store, "dev", page(Some(4))).await, vec![3, 1]);
    assert!(numbers(&store, "dev", page(Some(1))).await.is_empty());
    assert!(
        numbers(&store, "none", ActivityFilter::default())
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn list_answers_at_most_max_list() {
    let store = SqliteStore::open_in_memory().unwrap();
    let batch: Vec<ActivityEntry> = (1..=(MAX_LIST as u64 + 5))
        .map(|n| allowed("dev", n, n as i64))
        .collect();
    store.append_activity(&batch).await.unwrap();
    let all = ActivityFilter {
        limit: Some(MAX_LIST * 2),
        ..Default::default()
    };
    let listed = numbers(&store, "dev", all).await;
    assert_eq!(listed.len(), MAX_LIST);
    assert_eq!(listed[0], MAX_LIST as u64 + 5);
}

/// One use of each kind, with what the totals must make of it.
fn mixed(workspace: &str) -> Vec<ActivityEntry> {
    use ActivityInterface as I;
    use ActivityOutcome as O;
    use papote_core::plugin::activity::PROCESS_STARTED;
    let one = |n: u64, plugin: &str, i: I, o: O, bytes: u64, reason: Option<&str>| {
        let owner = papote_core::plugin::names::GrantOwner::parse(plugin).unwrap();
        let mut a = Activity::one(ws(workspace), owner, i, "t".into(), o, bytes, None);
        a.reason = reason.map(str::to_owned);
        if i == I::Filesystem {
            a.count = 4;
        }
        ActivityEntry {
            number: n,
            at: Timestamp(i64::try_from(n).unwrap() * 1_000),
            activity: a,
        }
    };
    vec![
        one(1, "git", I::Http, O::Allowed, 100, None),
        one(2, "git", I::Sockets, O::Allowed, 20, None),
        one(3, "git", I::Proxy, O::Allowed, 3_000, Some("ended: reset")),
        one(4, "git", I::Process, O::Allowed, 0, Some(PROCESS_STARTED)),
        one(5, "git", I::Process, O::Allowed, 77, Some("exit 0")),
        one(6, "git", I::Secrets, O::Allowed, 0, None),
        one(7, "git", I::Filesystem, O::Allowed, 9, None),
        one(8, "git", I::Http, O::Refused, 0, Some("not granted")),
        one(
            9,
            "git",
            I::Process,
            O::Failed,
            0,
            Some("program-missing: rg"),
        ),
        one(10, "demo", I::Filesystem, O::Refused, 0, None),
        one(
            11,
            "papote",
            I::Process,
            O::Allowed,
            0,
            Some(PROCESS_STARTED),
        ),
        // Changes of the grant count nowhere, and give a plugin with only those no row.
        one(12, "git", I::Grant, O::Allowed, 0, Some("network")),
        one(13, "git", I::Grant, O::Revoked, 0, Some("files.read")),
        one(14, "solo", I::Grant, O::Revoked, 0, Some("network")),
    ]
}

#[tokio::test]
async fn grant_entries_are_listed_and_filtered_but_never_counted() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.append_activity(&mixed("main")).await.unwrap();
    let revoked = ActivityFilter {
        outcome: Some(ActivityOutcome::Revoked),
        ..Default::default()
    };
    assert_eq!(numbers(&store, "main", revoked).await, [14, 13]);
    let listed = store
        .list_activity(&ws("main"), &ActivityFilter::default())
        .await
        .unwrap();
    let grants = listed
        .iter()
        .filter(|e| e.activity.interface == ActivityInterface::Grant)
        .count();
    assert_eq!(grants, 3);
    let usage = store.activity_usage(&ws("main"), None, None).await.unwrap();
    assert!(usage.iter().all(|u| u.plugin != "solo"));
    let git = usage.iter().find(|u| u.plugin == "git").unwrap();
    assert_eq!((git.refusals.count, git.failures.count), (1, 1));
}

#[tokio::test]
async fn usage_totals_match_the_cores_tally() {
    use papote_core::plugin::usage::tally;
    let store = SqliteStore::open_in_memory().unwrap();
    let main = mixed("main");
    store.append_activity(&main).await.unwrap();
    store.append_activity(&mixed("other")).await.unwrap();

    let all = store.activity_usage(&ws("main"), None, None).await.unwrap();
    assert_eq!(
        all,
        tally(&main),
        "the same totals, the other workspace left out"
    );
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].plugin, "git");
    assert_eq!((all[1].programs.count, all[1].programs.bytes), (1, 77));
    assert_eq!(all[1].files.count, 4);

    let git = store
        .activity_usage(&ws("main"), Some("git"), None)
        .await
        .unwrap();
    assert_eq!(git.len(), 1);
    assert_eq!(git[0], all[1]);

    // Since entry 8's time: only the refusal and the later uses.
    let late = store
        .activity_usage(&ws("main"), None, Some(Timestamp(8_000)))
        .await
        .unwrap();
    let late_entries: Vec<_> = main.iter().filter(|e| e.at.0 >= 8_000).cloned().collect();
    assert_eq!(late, tally(&late_entries));
    assert_eq!(late[1].refusals.count, 1);
    assert_eq!(late[1].network.count, 0);

    assert!(
        store
            .activity_usage(&ws("none"), None, None)
            .await
            .unwrap()
            .is_empty()
    );
}
