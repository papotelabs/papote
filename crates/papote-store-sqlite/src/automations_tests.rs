// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use papote_core::plugin::added::PluginGrant;
use papote_core::store::Store;
use serde_json::json;

fn at(workspace: &str, plugin: &str, key: &str) -> AutomationRef {
    AutomationRef {
        workspace: WorkspaceSlug::parse(workspace).unwrap(),
        plugin: PluginId::parse(plugin).unwrap(),
        key: key.into(),
    }
}

fn note() -> AutomationRef {
    at("dev", "dashboard", "p1")
}

/// Run `n` of `automation`, started at `started`, still going.
fn run(automation: &AutomationRef, n: u8, started: i64) -> AutomationRun {
    AutomationRun {
        automation: automation.clone(),
        run: RunId::parse(&format!("r_{n:0>26}")).unwrap(),
        conversation: ConversationId::parse(&format!("c_{n:0>26}")).unwrap(),
        started_at: Timestamp(started),
        end: None,
    }
}

fn ended(at: i64, error: Option<&str>) -> RunEnd {
    RunEnd {
        at: Timestamp(at),
        ok: error.is_none(),
        error: error.map(str::to_owned),
    }
}

/// Starts `r`, its automation approved as `h`.
async fn start(store: &SqliteStore, r: &AutomationRun) -> Result<bool, StoreError> {
    let approved = store.approve_automation(&r.automation, "h", "h").await;
    assert!(approved.unwrap());
    store.start_automation_run(r, "h").await
}

/// Starts run `n` at `started` and ends it one millisecond later.
async fn finished(store: &SqliteStore, automation: &AutomationRef, n: u8, started: i64) {
    let r = run(automation, n, started);
    assert!(start(store, &r).await.unwrap());
    assert!(
        store
            .end_automation_run(&r.run, ended(started + 1, None))
            .await
            .unwrap()
    );
}

async fn approved(store: &SqliteStore, a: &AutomationRef) -> Option<String> {
    let all = store
        .automation_approvals(&a.workspace, &a.plugin)
        .await
        .unwrap();
    all.get(&a.key).cloned()
}

fn numbers(runs: &[AutomationRun]) -> Vec<i64> {
    runs.iter().map(|r| r.started_at.0).collect()
}

#[tokio::test]
async fn an_approval_with_a_stale_hash_is_refused() {
    let store = SqliteStore::open_in_memory().unwrap();
    let a = note();
    // The panel showed `old`; the core holds `new`.
    assert!(!store.approve_automation(&a, "old", "new").await.unwrap());
    assert_eq!(approved(&store, &a).await, None);
    assert!(store.approve_automation(&a, "new", "new").await.unwrap());
    assert_eq!(approved(&store, &a).await.as_deref(), Some("new"));
    // A stale press later leaves the approval as it is; a current one replaces it.
    assert!(!store.approve_automation(&a, "new", "newer").await.unwrap());
    assert_eq!(approved(&store, &a).await.as_deref(), Some("new"));
    assert!(
        store
            .approve_automation(&a, "newer", "newer")
            .await
            .unwrap()
    );
    assert_eq!(approved(&store, &a).await.as_deref(), Some("newer"));
    // Per workspace, plugin and key.
    for elsewhere in [
        at("other", "dashboard", "p1"),
        at("dev", "notes", "p1"),
        at("dev", "dashboard", "p2"),
    ] {
        assert_eq!(approved(&store, &elsewhere).await, None);
    }
}

#[tokio::test]
async fn revoking_removes_the_approval_the_runs_and_the_schedule() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (a, kept) = (note(), at("dev", "dashboard", "p2"));
    let schedule = AutomationSchedule {
        next_due: Some(Timestamp(900)),
        last_skipped: Some(Timestamp(400)),
    };
    for (n, automation) in [(1, &a), (3, &kept)] {
        assert!(
            store
                .approve_automation(automation, "h", "h")
                .await
                .unwrap()
        );
        finished(&store, automation, n, 100).await;
        store
            .set_automation_schedule(automation, schedule)
            .await
            .unwrap();
    }
    assert!(start(&store, &run(&a, 2, 200)).await.unwrap());

    let removed = store.revoke_automation(&a).await.unwrap();

    assert_eq!(numbers(&removed), [200, 100]);
    assert_eq!(approved(&store, &a).await, None);
    assert!(store.automation_runs(&a).await.unwrap().is_empty());
    let schedules = store
        .automation_schedules(&a.workspace, &a.plugin)
        .await
        .unwrap();
    assert_eq!(schedules, [("p2".to_owned(), schedule)].into());
    assert_eq!(approved(&store, &kept).await.as_deref(), Some("h"));
    assert_eq!(store.automation_runs(&kept).await.unwrap().len(), 1);
    // Nothing left: revoking again removes nothing.
    assert!(store.revoke_automation(&a).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_run_starts_once_ends_once_and_lists_newest_first() {
    let store = SqliteStore::open_in_memory().unwrap();
    let a = note();
    let first = run(&a, 1, 100);
    assert!(start(&store, &first).await.unwrap());
    assert_eq!(
        store.automation_runs(&a).await.unwrap(),
        std::slice::from_ref(&first)
    );
    // One run at most: a second one does not start while the first goes on.
    assert!(!start(&store, &run(&a, 2, 150)).await.unwrap());
    // Another automation is not held back.
    let other = at("dev", "dashboard", "p2");
    assert!(start(&store, &run(&other, 3, 150)).await.unwrap());

    let failed = ended(180, Some("Turn cap reached: 100 of 100 steps"));
    assert!(
        store
            .end_automation_run(&first.run, failed.clone())
            .await
            .unwrap()
    );
    // The first end stands; an unknown run ends nothing.
    assert!(
        !store
            .end_automation_run(&first.run, ended(190, None))
            .await
            .unwrap()
    );
    let unknown = run(&a, 9, 0).run;
    assert!(
        !store
            .end_automation_run(&unknown, ended(190, None))
            .await
            .unwrap()
    );

    // A run id is never recorded twice.
    assert!(start(&store, &run(&a, 3, 190)).await.is_err());
    let second = run(&a, 2, 200);
    assert!(start(&store, &second).await.unwrap());
    let listed = store.automation_runs(&a).await.unwrap();
    assert_eq!(numbers(&listed), [200, 100]);
    assert_eq!(listed[0], second);
    assert_eq!(listed[1].end, Some(failed));
    assert_eq!(listed[1].conversation, first.conversation);
}

#[tokio::test]
async fn purging_keeps_the_newest_runs_and_never_removes_one_going() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (a, other) = (note(), at("dev", "dashboard", "p2"));
    for n in 1..=6 {
        finished(&store, &a, n, i64::from(n) * 100).await;
    }
    finished(&store, &other, 7, 50).await;

    let removed = store.purge_automation_runs(&a, 5).await.unwrap();
    assert_eq!(numbers(&removed), [100]);
    let kept = store.automation_runs(&a).await.unwrap();
    assert_eq!(numbers(&kept), [600, 500, 400, 300, 200]);
    assert!(store.purge_automation_runs(&a, 5).await.unwrap().is_empty());
    assert_eq!(store.automation_runs(&other).await.unwrap().len(), 1);

    // A run still going is kept even past the count: its end must find its row.
    assert!(start(&store, &run(&other, 8, 60)).await.unwrap());
    let removed = store.purge_automation_runs(&other, 0).await.unwrap();
    assert_eq!(numbers(&removed), [50]);
    let left = store.automation_runs(&other).await.unwrap();
    assert_eq!(numbers(&left), [60]);
    assert_eq!(left[0].end, None);
}

#[tokio::test]
async fn runs_left_open_by_a_closed_papote_are_marked_failed() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (a, other) = (note(), at("other", "dashboard", "p1"));
    finished(&store, &a, 1, 100).await;
    assert!(start(&store, &run(&a, 2, 200)).await.unwrap());
    // Started after the time given (the clock was set back): it never ends before its start.
    assert!(start(&store, &run(&other, 3, 900)).await.unwrap());

    let closed = store
        .fail_open_automation_runs(Timestamp(500))
        .await
        .unwrap();

    let failed = |at| Some(ended(at, Some("Papote closed during the run")));
    assert_eq!(numbers(&closed), [200, 900]);
    assert_eq!(closed[0].end, failed(500));
    assert_eq!(closed[1].end, failed(900));
    let listed = store.automation_runs(&a).await.unwrap();
    assert_eq!(listed[0].end, failed(500));
    assert_eq!(
        listed[1].end,
        Some(ended(101, None)),
        "an ended run is left"
    );
    assert_eq!(store.automation_runs(&other).await.unwrap(), closed[1..]);
    // Nothing is open any more, so the automation may run again.
    assert!(
        store
            .fail_open_automation_runs(Timestamp(600))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(start(&store, &run(&a, 4, 700)).await.unwrap());
}

#[tokio::test]
async fn a_schedule_is_replaced_per_key() {
    let store = SqliteStore::open_in_memory().unwrap();
    let a = note();
    let due = |next_due: Option<i64>, last_skipped: Option<i64>| AutomationSchedule {
        next_due: next_due.map(Timestamp),
        last_skipped: last_skipped.map(Timestamp),
    };
    store
        .set_automation_schedule(&a, due(Some(900), None))
        .await
        .unwrap();
    store
        .set_automation_schedule(&a, due(None, Some(400)))
        .await
        .unwrap();
    let schedules = store
        .automation_schedules(&a.workspace, &a.plugin)
        .await
        .unwrap();
    assert_eq!(schedules, [("p1".to_owned(), due(None, Some(400)))].into());
}

#[tokio::test]
async fn the_rows_go_with_the_plugin_and_with_the_workspace() {
    let store = SqliteStore::open_in_memory().unwrap();
    let grant = |plugin: &str| -> PluginGrant {
        serde_json::from_value(json!({
            "plugin": plugin, "version": "1.0.0", "permissions": {}, "programPaths": {},
            "backend": "wasm", "componentSha256": "00", "addedAt": 0
        }))
        .unwrap()
    };
    let ws = crate::tests::records().workspaces[0].clone();
    assert!(store.insert_workspace(&ws).await.unwrap());
    let slug = ws.slug.as_str();
    let (dashboard, notes) = (at(slug, "dashboard", "p1"), at(slug, "notes", "p1"));
    for (n, automation) in [(1, &dashboard), (2, &notes)] {
        assert!(
            store
                .approve_automation(automation, "h", "h")
                .await
                .unwrap()
        );
        finished(&store, automation, n, 100).await;
        store
            .set_automation_schedule(automation, AutomationSchedule::default())
            .await
            .unwrap();
    }
    let rows = |store: &SqliteStore| {
        let conn = store.conn.lock().unwrap();
        [
            "automation_approvals",
            "automation_runs",
            "automation_schedule",
        ]
        .map(|table| {
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        })
    };
    assert_eq!(rows(&store), [2, 2, 2]);

    // `notes` leaves the workspace's added list: added again, it runs nothing until approved.
    store
        .set_added_plugins(&ws.slug, vec![grant("dashboard")])
        .await
        .unwrap();
    assert_eq!(rows(&store), [1, 1, 1]);
    assert_eq!(approved(&store, &notes).await, None);
    assert_eq!(approved(&store, &dashboard).await.as_deref(), Some("h"));
    // Its run's conversation is marked for the core to purge, in the same write.
    let marked = store.automation_cleanups().await.unwrap();
    assert_eq!(
        marked.iter().map(|r| &r.automation).collect::<Vec<_>>(),
        [&notes]
    );

    store
        .delete_workspace(&ws.slug, Timestamp(9))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rows(&store), [0, 0, 0]);
    // The workspace's runs too; the marks outlive it.
    let marked = store.automation_cleanups().await.unwrap();
    assert_eq!(marked.len(), 2);
}

#[tokio::test]
async fn a_run_is_admitted_only_under_the_hash_approved_now() {
    let store = SqliteStore::open_in_memory().unwrap();
    let a = note();
    let first = run(&a, 1, 100);
    // Never approved, or approved under another hash: not recorded.
    assert!(!store.start_automation_run(&first, "h").await.unwrap());
    assert!(store.approve_automation(&a, "h", "h").await.unwrap());
    assert!(!store.start_automation_run(&first, "older").await.unwrap());
    // Turned off before the launch was recorded: the revoke wins.
    store.revoke_automation(&a).await.unwrap();
    assert!(!store.start_automation_run(&first, "h").await.unwrap());
    assert!(store.automation_runs(&a).await.unwrap().is_empty());
    assert!(store.approve_automation(&a, "h", "h").await.unwrap());
    assert!(store.start_automation_run(&first, "h").await.unwrap());
}

#[tokio::test]
async fn removed_runs_stay_marked_until_their_conversations_are_gone() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (a, other) = (note(), at("dev", "dashboard", "p2"));
    for n in 1..=3 {
        finished(&store, &a, n, i64::from(n) * 100).await;
    }
    finished(&store, &other, 4, 50).await;
    assert!(store.automation_cleanups().await.unwrap().is_empty());
    // A purge past the count and a revoke each mark what they remove.
    let purged = store.purge_automation_runs(&a, 2).await.unwrap();
    assert_eq!(numbers(&purged), [100]);
    let revoked = store.revoke_automation(&other).await.unwrap();
    let marked = store.automation_cleanups().await.unwrap();
    assert_eq!(numbers(&marked), [50, 100], "oldest first");
    assert_eq!(marked[0], revoked[0]);
    // A mark goes once its conversation is gone; an unknown one changes nothing.
    let gone = [purged[0].conversation.clone(), run(&a, 9, 0).conversation];
    store.automation_cleaned(&gone).await.unwrap();
    assert_eq!(numbers(&store.automation_cleanups().await.unwrap()), [50]);
    // Kept apart from the runs: the automation's kept runs are as they were.
    assert_eq!(
        numbers(&store.automation_runs(&a).await.unwrap()),
        [300, 200]
    );
}

#[tokio::test]
async fn a_run_never_recorded_is_marked_alone_and_once() {
    let store = SqliteStore::open_in_memory().unwrap();
    let unrecorded = run(&note(), 7, 70);
    store.mark_automation_cleanup(&unrecorded).await.unwrap();
    store.mark_automation_cleanup(&unrecorded).await.unwrap();
    let marked = store.automation_cleanups().await.unwrap();
    assert_eq!(marked, std::slice::from_ref(&unrecorded));
    assert!(store.automation_runs(&note()).await.unwrap().is_empty());
    store
        .automation_cleaned(std::slice::from_ref(&unrecorded.conversation))
        .await
        .unwrap();
    assert!(store.automation_cleanups().await.unwrap().is_empty());
}
