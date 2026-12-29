//! The Web Push subscriptions over SQLite: one per endpoint, the cap, the guarded removal of a
//! push service's "gone", the access key's fingerprint, and migration 38 on a database at 37.

use super::super::SqliteStore;
use super::super::schema::{MIGRATIONS, run_steps};
use papote_core::ids::PushSubscriptionId;
use papote_core::notification::NotificationKind;
use papote_core::push::{PushPrefs, PushStore, PushSubscription};
use papote_core::time::Timestamp;
use rusqlite::Connection;
use std::collections::BTreeMap;

fn id(n: u32) -> PushSubscriptionId {
    PushSubscriptionId::parse(&format!("ps_{n:026}")).unwrap()
}

fn prefs() -> PushPrefs {
    PushPrefs {
        kinds: vec![NotificationKind::NeedsYou],
        show_text: true,
        workspaces: BTreeMap::new(),
        dnd_until: None,
        nightly: false,
        time_zone: "UTC".into(),
    }
}

fn sub(n: u32, endpoint: &str, used: i64) -> PushSubscription {
    PushSubscription {
        id: id(n),
        endpoint: endpoint.into(),
        p256dh: vec![4; 65],
        auth: vec![n as u8; 16],
        prefs: prefs(),
        last_used: Timestamp(used),
    }
}

#[tokio::test]
async fn one_subscription_per_endpoint_and_the_previous_one_replaced() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert!(
        store
            .save_push_subscription(&sub(1, "https://a/1", 1), None, 16)
            .await
            .unwrap()
            .is_empty()
    );
    // The same endpoint saved again under a new id: the old row goes.
    let removed = store
        .save_push_subscription(&sub(2, "https://a/1", 2), None, 16)
        .await
        .unwrap();
    assert_eq!(removed, [id(1)]);
    // A changed endpoint naming the previous subscription replaces it.
    let removed = store
        .save_push_subscription(&sub(3, "https://a/2", 3), Some(&id(2)), 16)
        .await
        .unwrap();
    assert_eq!(removed, [id(2)]);
    let all = store.push_subscriptions().await.unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0], sub(3, "https://a/2", 3));
    assert_eq!(
        store.push_subscription(&id(3)).await.unwrap(),
        Some(sub(3, "https://a/2", 3))
    );
    assert_eq!(store.push_subscription(&id(9)).await.unwrap(), None);
}

#[tokio::test]
async fn at_the_cap_the_one_longest_unused_goes_with_the_insert() {
    let store = SqliteStore::open_in_memory().unwrap();
    for n in 1..=3 {
        store
            .save_push_subscription(
                &sub(n, &format!("https://a/{n}"), i64::from(10 - n)),
                None,
                3,
            )
            .await
            .unwrap();
    }
    // 3 is the longest unused (used at 7); a fourth, even older, is kept: it was just saved.
    let removed = store
        .save_push_subscription(&sub(4, "https://a/4", 1), None, 3)
        .await
        .unwrap();
    assert_eq!(removed, [id(3)]);
    let kept: Vec<_> = store
        .push_subscriptions()
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(kept, [id(1), id(2), id(4)]);
    // Used since: 1 is no longer the one to go.
    store
        .touch_push_subscription(&id(1), Timestamp(50))
        .await
        .unwrap();
    assert!(
        store
            .set_push_prefs(&id(4), &prefs(), Timestamp(40))
            .await
            .unwrap()
    );
    let removed = store
        .save_push_subscription(&sub(5, "https://a/5", 60), None, 3)
        .await
        .unwrap();
    assert_eq!(removed, [id(2)]);
    assert!(
        !store
            .set_push_prefs(&id(2), &prefs(), Timestamp(70))
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_gone_removes_only_the_endpoint_that_was_sent_to() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .save_push_subscription(&sub(1, "https://a/1", 1), None, 16)
        .await
        .unwrap();
    // Saved again since with another endpoint, under the same id: the 410 for the old one
    // leaves it.
    let mut moved = sub(1, "https://a/2", 2);
    moved.endpoint = "https://a/2".into();
    store
        .save_push_subscription(&moved, Some(&id(1)), 16)
        .await
        .unwrap();
    assert!(
        !store
            .delete_push_subscription_at(&id(1), "https://a/1")
            .await
            .unwrap()
    );
    assert!(store.push_subscription(&id(1)).await.unwrap().is_some());
    assert!(
        store
            .delete_push_subscription_at(&id(1), "https://a/2")
            .await
            .unwrap()
    );
    assert!(store.push_subscriptions().await.unwrap().is_empty());
}

#[tokio::test]
async fn removals_by_id_and_all() {
    let store = SqliteStore::open_in_memory().unwrap();
    for n in 1..=3 {
        store
            .save_push_subscription(&sub(n, &format!("https://a/{n}"), 1), None, 16)
            .await
            .unwrap();
    }
    assert_eq!(
        store
            .delete_push_subscriptions(&[id(1), id(9)])
            .await
            .unwrap(),
        1
    );
    assert_eq!(store.delete_all_push_subscriptions().await.unwrap(), 2);
}

#[tokio::test]
async fn a_changed_access_key_drops_every_subscription() {
    let store = SqliteStore::open_in_memory().unwrap();
    // The first start keeps the fingerprint; nothing to drop.
    assert!(!store.check_push_key("aa").await.unwrap());
    store
        .save_push_subscription(&sub(1, "https://a/1", 1), None, 16)
        .await
        .unwrap();
    assert!(
        !store.check_push_key("aa").await.unwrap(),
        "the same key keeps them"
    );
    assert_eq!(store.push_subscriptions().await.unwrap().len(), 1);
    assert!(store.check_push_key("bb").await.unwrap());
    assert!(store.push_subscriptions().await.unwrap().is_empty());
    assert!(!store.check_push_key("bb").await.unwrap());
}

#[tokio::test]
async fn a_row_that_no_longer_reads_is_skipped_in_the_listing() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .save_push_subscription(&sub(1, "https://a/1", 1), None, 16)
        .await
        .unwrap();
    store
        .save_push_subscription(&sub(2, "https://a/2", 1), None, 16)
        .await
        .unwrap();
    {
        let conn = store.conn.lock().unwrap();
        conn.execute(
            "UPDATE push_subscriptions SET prefs = '{}' WHERE id = ?1",
            [id(1).as_str()],
        )
        .unwrap();
    }
    let all = store.push_subscriptions().await.unwrap();
    assert_eq!(all.len(), 1);
    assert!(store.push_subscription(&id(1)).await.is_err());
}

#[test]
fn migration_38_adds_the_tables_to_a_database_at_37() {
    let mut conn = Connection::open_in_memory().unwrap();
    run_steps(&mut conn, &MIGRATIONS[..37], 0).unwrap();
    conn.execute(
        "INSERT INTO notifications (id, workspace, conversation, at, read, body) \
         VALUES ('n_1', NULL, NULL, 1, 0, '{}')",
        [],
    )
    .unwrap();
    let store = SqliteStore::with(conn).unwrap();
    assert_eq!(store.version(), MIGRATIONS.len());
    let conn = store.conn.lock().unwrap();
    let kept: i64 = conn
        .query_row("SELECT count(*) FROM notifications", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, 1, "the rows already there are kept");
    for table in ["push_subscriptions", "push_meta"] {
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "{table}");
    }
}
