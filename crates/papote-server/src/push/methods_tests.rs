//! The `push.*` methods against the wrong caller and the slow store: who may tie an id to its
//! session, the test's rate limit, a test cut by the stop, the signing key's read under the
//! send's deadline.

use super::*;
use crate::network::PublicOrigin;
use crate::push::test_rig::{
    Browser, FakeTransport, HangingSecrets, Rig, WAIT, endpoint, fast, prefs, wait_until,
};
use crate::push::{PushPolicy, PushPorts, SendTimings};
use papote_core::fakes::{CountingIds, FakeClock};
use papote_store_sqlite::SqliteStore;

/// Binds the connection `conn` with a new session of `rig`; its value.
fn signed_in(rig: &Rig, conn: ConnId) -> String {
    let session = rig.sessions.create().unwrap();
    rig.push
        .bind(conn, rig.sessions.watch(&session).map(|w| w.serial()));
    session
}

#[tokio::test]
async fn naming_another_devices_id_does_not_tie_it_to_this_session() {
    let rig = Rig::start(FakeTransport::replying(vec![])).await;
    signed_in(&rig, 1);
    let laptop_session = signed_in(&rig, 2);
    let phone = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    let laptop = rig
        .subscribe(2, &Browser::new(), &endpoint(2), prefs(&["notify"], true))
        .await;
    assert_ne!(phone, laptop);
    // The laptop's connection names the phone's id.
    let update = json!({ "id": phone, "prefs": prefs(&["notify"], false) });
    assert_eq!(
        rig.call(2, "push.updatePrefs", update).await.unwrap(),
        json!({ "known": true })
    );
    rig.call(2, "push.front", json!({ "id": phone, "front": false }))
        .await
        .unwrap();
    // Its sign-out removes the laptop's subscription alone.
    assert!(rig.sessions.end(&laptop_session));
    wait_until(|| async { rig.kept().await == [phone.clone()] }).await;
}

#[tokio::test]
async fn after_a_restart_the_session_that_names_an_id_takes_it_with_its_sign_out() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let before = Rig::on(
        store.clone(),
        store.clone(),
        FakeTransport::replying(vec![]),
        "fp",
    )
    .await;
    signed_in(&before, 1);
    let phone = before
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    before.push.shutdown();
    // New sessions (memory only): the id is tied to none until the shell names it.
    let after = Rig::on(store.clone(), store, FakeTransport::replying(vec![]), "fp").await;
    let session = signed_in(&after, 1);
    let update = json!({ "id": phone, "prefs": prefs(&["notify"], true) });
    assert_eq!(
        after.call(1, "push.updatePrefs", update).await.unwrap(),
        json!({ "known": true })
    );
    assert!(after.sessions.end(&session));
    wait_until(|| async { after.kept().await.is_empty() }).await;
}

#[tokio::test]
async fn a_session_signed_out_during_its_handshake_saves_nothing() {
    let rig = Rig::start(FakeTransport::replying(vec![])).await;
    let session = rig.sessions.create().unwrap();
    // The front door took the watch, then the session signed out, then the socket was bound.
    let watch = rig.sessions.watch(&session).unwrap();
    assert!(rig.sessions.end(&session));
    rig.push.bind(1, Some(watch.serial()));
    let params = Browser::new().params(&endpoint(1), prefs(&["notify"], true));
    let e = rig.call(1, "push.subscribe", params).await.unwrap_err();
    assert_eq!(e.data, Some(json!({ "reason": "session-ended" })));
    assert!(rig.kept().await.is_empty());
}

#[tokio::test]
async fn made_up_ids_do_not_use_up_the_tests() {
    let rig = Rig::start(FakeTransport::replying(vec![])).await;
    for n in 0..100u32 {
        let made_up = json!({ "id": format!("ps_{n:026}") });
        assert_eq!(
            rig.call(1, "push.test", made_up).await.unwrap(),
            json!({ "outcome": "gone" })
        );
    }
    let id = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&[], false))
        .await;
    assert_eq!(
        rig.call(1, "push.test", json!({ "id": id })).await.unwrap(),
        json!({ "outcome": "delivered" })
    );
}

#[tokio::test]
async fn a_stop_ends_a_test_push_on_its_way() {
    let transport = FakeTransport::hanging();
    // A deadline the test never reaches: only the stop can end the push.
    let timings = SendTimings {
        deadline: Duration::from_secs(3600),
        ..fast()
    };
    let rig = Rig::with_timings(transport.clone(), timings).await;
    let id = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&[], false))
        .await;
    let push = rig.push.clone();
    let testing = tokio::spawn(async move { push.call(1, "push.test", json!({ "id": id })).await });
    transport.wait_sent(1).await;
    rig.push.shutdown();
    let answer = tokio::time::timeout(WAIT, testing)
        .await
        .expect("the stop ended it")
        .unwrap()
        .expect("a push method")
        .unwrap();
    assert_eq!(answer, json!({ "outcome": "unreachable" }));
}

#[tokio::test]
async fn the_send_deadline_covers_the_signing_keys_read() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let transport = FakeTransport::replying(vec![]);
    let ports = PushPorts {
        store: store.clone(),
        policy: PushPolicy::public(),
        transport: Some(transport.clone()),
        timings: fast(),
    };
    let secrets = Arc::new(HangingSecrets::new(1, 0));
    let clock = Arc::new(FakeClock::default());
    let push = Push::new(
        ports,
        secrets,
        store,
        clock,
        Arc::new(CountingIds::default()),
    );
    let public = PublicOrigin::parse("https://papote.example").unwrap();
    push.activate(&public, "fp".to_owned(), None);
    push.started().await.unwrap();
    let sub = Browser::new().subscription("ps_01JD3X9A2K0000000000000000", &endpoint(1));
    // No store call is under way from here: the paused clock moves only to the next deadline.
    tokio::time::pause();
    let began = tokio::time::Instant::now();
    let step = sender::send_once(&push.0, &sub, payload::test(), "normal", 1).await;
    // The paused clock jumps to the deadline (rounded up to the timer's millisecond).
    let took = began.elapsed();
    assert!(took >= fast().deadline, "{took:?}");
    assert!(
        took < fast().deadline + Duration::from_millis(50) && took < crate::push::key::KEY_WAIT,
        "the try's deadline, before the key's own wait: {took:?}"
    );
    assert_eq!(step, sender::Step::Retry(fast().backoff));
    assert_eq!(transport.count(), 0);
}
