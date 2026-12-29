//! The push service's lifecycle and methods: off on the local sidecar, the checks of a
//! subscribe, the access key's change, sign-outs and their race with a subscribe, and the
//! settings page's test push.

use super::test_rig::{Browser, FakeTransport, Rig, endpoint, prefs, wait_until};
use super::*;
use crate::rpc::codes;
use papote_core::fakes::{CountingIds, FakeClock, RecordingSink};
use papote_core::notification::{NewNotification, NotificationKind, Notifications};
use papote_core::push::{PushPrefs, PushSubscription};
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::store::StoreError;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};

#[tokio::test]
async fn the_local_sidecar_says_not_remote_refuses_the_rest_and_makes_no_key() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let secrets = Arc::new(MemorySecretStore::new(true));
    let push = Push::new(
        PushPorts::new(store.clone()),
        secrets.clone(),
        store,
        Arc::new(FakeClock::default()),
        Arc::new(CountingIds::default()),
    );
    let status = push
        .call(1, "push.status", Value::Null)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        status,
        json!({ "available": false, "reason": "not-remote" })
    );
    let browser = Browser::new();
    let refused = push
        .call(
            1,
            "push.subscribe",
            browser.params(&endpoint(1), prefs(&["needs-you"], true)),
        )
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, codes::CONFLICT);
    assert_eq!(refused.data, Some(json!({ "reason": "not-remote" })));
    for method in [
        "push.updatePrefs",
        "push.unsubscribe",
        "push.test",
        "push.front",
    ] {
        let e = push.call(1, method, json!({})).await.unwrap().unwrap_err();
        assert_eq!(e.code, codes::CONFLICT, "{method}");
    }
    assert!(secrets.keys().await.unwrap().is_empty(), "no key was made");
    assert!(push.0.transport.get().is_none(), "no client was made");
    // A new entry is not even queued, and the bell raises it all the same.
    let hub = Arc::new(RecordingSink::default());
    let tap = Arc::new(PushTap::new(hub, push.clone()));
    let bell = Notifications::new(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        tap,
        Arc::new(FakeClock::default()),
        Arc::new(CountingIds::default()),
    );
    bell.raise(NewNotification::new(NotificationKind::NeedsYou, "x"))
        .await
        .unwrap();
    assert!(push.0.pending.map().is_empty());
}

#[tokio::test]
async fn a_hung_push_service_never_delays_the_bell() {
    let transport = FakeTransport::hanging();
    let rig = Rig::start(transport.clone()).await;
    rig.subscribe(
        1,
        &Browser::new(),
        &endpoint(1),
        prefs(&["needs-you", "notify"], true),
    )
    .await;
    for n in 0..3 {
        // Each raise answers while the pushes before it hang.
        let entry = rig
            .raise(NotificationKind::NeedsYou, &format!("entry {n}"))
            .await;
        assert!(entry.id.as_str().starts_with("n_"));
    }
    transport.wait_sent(1).await;
    assert_eq!(rig.hub.notifications().len(), 3);
}

#[tokio::test]
async fn status_gives_the_public_key_kept_in_the_secret_store() {
    let rig = Rig::start(FakeTransport::replying(vec![])).await;
    let status = rig.call(1, "push.status", Value::Null).await.unwrap();
    assert_eq!(status["available"], true);
    let key = status["publicKey"].as_str().unwrap();
    use base64::Engine;
    let point = crypto::B64.decode(key).unwrap();
    assert!(crypto::is_p256_point(&point));
    let kept = rig.secrets.keys().await.unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].to_string(), "secret:papote/push.vapid");
    let again = rig.call(1, "push.status", Value::Null).await.unwrap();
    assert_eq!(again["publicKey"], status["publicKey"], "made once");
}

#[tokio::test]
async fn a_subscribe_checks_its_endpoint_keys_and_prefs() {
    let rig = Rig::start(FakeTransport::replying(vec![])).await;
    let b = Browser::new();
    let ok = prefs(&["needs-you"], true);
    let mut unknown = b.params("https://push.example.com/abc/secret-part", ok.clone());
    let e = rig
        .call(1, "push.subscribe", unknown.take())
        .await
        .unwrap_err();
    assert_eq!(e.code, codes::INVALID_PARAMS);
    assert_eq!(
        e.data,
        Some(json!({ "reason": "unknown-push-service", "host": "push.example.com" }))
    );
    assert!(!e.message.contains("secret-part"));
    let e = rig
        .call(
            1,
            "push.subscribe",
            b.params("http://fcm.googleapis.com/x", ok.clone()),
        )
        .await
        .unwrap_err();
    assert_eq!(e.data, Some(json!({ "reason": "bad-endpoint" })));
    let bad_keys = [
        ("p256dh", json!("AAAA")),
        ("p256dh", json!(format!("B{}", "A".repeat(86)))),
        ("auth", json!("AAAA")),
        ("auth", json!("not base64 !")),
    ];
    for (field, value) in bad_keys {
        let mut p = b.params(&endpoint(1), ok.clone());
        p[field] = value;
        let e = rig.call(1, "push.subscribe", p).await.unwrap_err();
        assert_eq!(e.data, Some(json!({ "reason": "bad-keys" })), "{field}");
    }
    let bad_prefs = [
        json!({ "kinds": ["notify", "notify"], "showText": true, "nightly": false, "timeZone": "UTC" }),
        json!({ "kinds": [], "showText": true, "nightly": false, "timeZone": "Mars/Base" }),
        json!({ "kinds": [], "showText": true, "nightly": false, "timeZone": "UTC", "dndUntil": -5 }),
        json!({ "kinds": ["nope"], "showText": true, "nightly": false, "timeZone": "UTC" }),
    ];
    for p in bad_prefs {
        let e = rig
            .call(1, "push.subscribe", b.params(&endpoint(1), p.clone()))
            .await
            .unwrap_err();
        assert_eq!(e.code, codes::INVALID_PARAMS, "{p}");
    }
    let mut extra = b.params(&endpoint(1), ok);
    extra["other"] = json!(1);
    assert!(rig.call(1, "push.subscribe", extra).await.is_err());
    assert!(rig.kept().await.is_empty());
}

#[tokio::test]
async fn subscribe_update_and_unsubscribe() {
    let rig = Rig::start(FakeTransport::replying(vec![])).await;
    let b = Browser::new();
    let first = rig
        .subscribe(1, &b, &endpoint(1), prefs(&["notify"], true))
        .await;
    // The same endpoint again: one row, a new id.
    let second = rig
        .subscribe(1, &b, &endpoint(1), prefs(&["notify"], true))
        .await;
    assert_ne!(first, second);
    assert_eq!(rig.kept().await, std::slice::from_ref(&second));
    // A changed endpoint naming the previous one replaces it.
    let mut moved = b.params(&endpoint(2), prefs(&["notify"], true));
    moved["previous"] = json!(second);
    let answer = rig.call(1, "push.subscribe", moved).await.unwrap();
    let third: PushSubscriptionId = serde_json::from_value(answer["id"].clone()).unwrap();
    assert_eq!(rig.kept().await, std::slice::from_ref(&third));
    let update =
        |id: &PushSubscriptionId| json!({ "id": id, "prefs": prefs(&["needs-you"], false) });
    assert_eq!(
        rig.call(1, "push.updatePrefs", update(&third))
            .await
            .unwrap(),
        json!({ "known": true })
    );
    assert_eq!(
        rig.call(1, "push.updatePrefs", update(&first))
            .await
            .unwrap(),
        json!({ "known": false })
    );
    let kept = rig.store.push_subscription(&third).await.unwrap().unwrap();
    assert!(!kept.prefs.show_text);
    let gone = json!({ "id": third });
    assert_eq!(
        rig.call(1, "push.unsubscribe", gone.clone()).await.unwrap(),
        json!({ "removed": true })
    );
    assert_eq!(
        rig.call(1, "push.unsubscribe", gone).await.unwrap(),
        json!({ "removed": false })
    );
}

#[tokio::test]
async fn a_changed_access_key_drops_every_subscription_before_anything_is_sent() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let first = Rig::on(
        store.clone(),
        store.clone(),
        FakeTransport::replying(vec![]),
        "key-a",
    )
    .await;
    first
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    first.push.shutdown();
    // A restart with the same key keeps it.
    let same = Rig::on(
        store.clone(),
        store.clone(),
        FakeTransport::replying(vec![]),
        "key-a",
    )
    .await;
    assert_eq!(same.kept().await.len(), 1);
    same.push.shutdown();
    // Another key: gone before the service is ready to send.
    let other = FakeTransport::replying(vec![]);
    let changed = Rig::on(store.clone(), store, other.clone(), "key-b").await;
    assert!(changed.kept().await.is_empty());
    changed.raise(NotificationKind::Notify, "after").await;
    changed.settled().await;
    assert_eq!(other.count(), 0);
}

#[tokio::test]
async fn a_sign_out_removes_its_sessions_subscriptions_and_only_those() {
    let rig = Rig::start(FakeTransport::replying(vec![])).await;
    let (a, b) = (
        rig.sessions.create().unwrap(),
        rig.sessions.create().unwrap(),
    );
    rig.push.bind(1, rig.sessions.watch(&a).map(|w| w.serial()));
    rig.push.bind(2, rig.sessions.watch(&b).map(|w| w.serial()));
    let phone = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    let laptop = rig
        .subscribe(2, &Browser::new(), &endpoint(2), prefs(&["notify"], true))
        .await;
    assert!(rig.sessions.end(&a));
    wait_until(|| async { rig.kept().await == [laptop.clone()] }).await;
    assert!(!rig.kept().await.contains(&phone));
    // Everywhere: every one goes, tied or not.
    rig.push.bind(3, None);
    rig.subscribe(3, &Browser::new(), &endpoint(3), prefs(&["notify"], true))
        .await;
    assert_eq!(rig.sessions.end_all(), 1);
    wait_until(|| async { rig.kept().await.is_empty() }).await;
}

#[tokio::test]
async fn a_session_that_expires_or_is_evicted_keeps_its_subscription() {
    let clock = crate::sessions::test_clock::TestClock::new();
    let sessions = Arc::new(Sessions::new(clock.now_fn()));
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let rig = Rig::with_sessions(
        store.clone(),
        store,
        FakeTransport::replying(vec![]),
        "fp",
        sessions.clone(),
    )
    .await;
    let old = sessions.create().unwrap();
    rig.push.bind(1, sessions.watch(&old).map(|w| w.serial()));
    let kept = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    // Past its life: the old session is gone, its subscription kept.
    clock.advance(crate::sessions::SESSION_LIFE);
    assert!(!sessions.end(&old));
    let first = sessions.create().unwrap();
    rig.push.bind(2, sessions.watch(&first).map(|w| w.serial()));
    let evicted = rig
        .subscribe(2, &Browser::new(), &endpoint(2), prefs(&["notify"], true))
        .await;
    // Pushed out by newer sessions: kept too.
    for _ in 0..=crate::sessions::MAX_SESSIONS {
        sessions.create().unwrap();
    }
    assert!(!sessions.is_live(&first));
    let mut left = rig.kept().await;
    left.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut both = vec![kept, evicted];
    both.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    assert_eq!(left, both);
}

/// A subscription store that lets a session sign out while a save is under way.
struct SignOutDuringSave {
    inner: Arc<SqliteStore>,
    during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

#[async_trait::async_trait]
impl PushStore for SignOutDuringSave {
    async fn save_push_subscription(
        &self,
        s: &PushSubscription,
        r: Option<&PushSubscriptionId>,
        max: u32,
    ) -> Result<Vec<PushSubscriptionId>, StoreError> {
        let saved = self.inner.save_push_subscription(s, r, max).await;
        if let Some(sign_out) = self.during.lock().unwrap().take() {
            sign_out();
        }
        saved
    }
    async fn push_subscriptions(&self) -> Result<Vec<PushSubscription>, StoreError> {
        self.inner.push_subscriptions().await
    }
    async fn push_subscription(
        &self,
        id: &PushSubscriptionId,
    ) -> Result<Option<PushSubscription>, StoreError> {
        self.inner.push_subscription(id).await
    }
    async fn set_push_prefs(
        &self,
        id: &PushSubscriptionId,
        p: &PushPrefs,
        at: papote_core::time::Timestamp,
    ) -> Result<bool, StoreError> {
        self.inner.set_push_prefs(id, p, at).await
    }
    async fn touch_push_subscription(
        &self,
        id: &PushSubscriptionId,
        at: papote_core::time::Timestamp,
    ) -> Result<(), StoreError> {
        self.inner.touch_push_subscription(id, at).await
    }
    async fn delete_push_subscriptions(
        &self,
        ids: &[PushSubscriptionId],
    ) -> Result<usize, StoreError> {
        self.inner.delete_push_subscriptions(ids).await
    }
    async fn delete_push_subscription_at(
        &self,
        id: &PushSubscriptionId,
        e: &str,
    ) -> Result<bool, StoreError> {
        self.inner.delete_push_subscription_at(id, e).await
    }
    async fn delete_all_push_subscriptions(&self) -> Result<usize, StoreError> {
        self.inner.delete_all_push_subscriptions().await
    }
    async fn check_push_key(&self, f: &str) -> Result<bool, StoreError> {
        self.inner.check_push_key(f).await
    }
}

#[tokio::test]
async fn a_subscribe_under_way_when_its_session_signs_out_leaves_no_row() {
    let records = Arc::new(SqliteStore::open_in_memory().unwrap());
    let subs = Arc::new(SignOutDuringSave {
        inner: records.clone(),
        during: Mutex::new(None),
    });
    let rig = Rig::on(records, subs.clone(), FakeTransport::replying(vec![]), "fp").await;
    let session = rig.sessions.create().unwrap();
    rig.push
        .bind(1, rig.sessions.watch(&session).map(|w| w.serial()));
    let (sessions, value) = (rig.sessions.clone(), session.clone());
    *subs.during.lock().unwrap() = Some(Box::new(move || assert!(sessions.end(&value))));
    let e = rig
        .call(
            1,
            "push.subscribe",
            Browser::new().params(&endpoint(1), prefs(&["notify"], true)),
        )
        .await
        .unwrap_err();
    assert_eq!(e.data, Some(json!({ "reason": "session-ended" })));
    wait_until(|| async { rig.kept().await.is_empty() }).await;
    // And once signed out, the connection's next subscribe is refused before any save.
    let e = rig
        .call(
            1,
            "push.subscribe",
            Browser::new().params(&endpoint(2), prefs(&["notify"], true)),
        )
        .await
        .unwrap_err();
    assert_eq!(e.data, Some(json!({ "reason": "session-ended" })));
    assert!(rig.kept().await.is_empty());
}

#[tokio::test]
async fn a_test_push_is_marked_and_rate_limited() {
    let transport = FakeTransport::replying(vec![]);
    let rig = Rig::start(transport.clone()).await;
    let b = Browser::new();
    let id = rig.subscribe(1, &b, &endpoint(1), prefs(&[], false)).await;
    let test = json!({ "id": id });
    assert_eq!(
        rig.call(1, "push.test", test.clone()).await.unwrap(),
        json!({ "outcome": "delivered" })
    );
    let sent = transport.sent.lock().unwrap().pop().unwrap();
    assert_eq!(b.read(&sent.body), r#"{"v":1,"test":true}"#);
    assert_eq!(
        rig.call(1, "push.test", test).await.unwrap(),
        json!({ "outcome": "too-soon" })
    );
    let unknown = json!({ "id": "ps_01JD3X9A2K0000000000000000" });
    assert_eq!(
        rig.call(1, "push.test", unknown).await.unwrap(),
        json!({ "outcome": "gone" })
    );
}
