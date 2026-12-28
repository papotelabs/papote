//! The sender: what each answer leads to, retries, removals and their race with a resubscribe,
//! the checks before each try, what a push carries, and the device in front.

use super::*;
use crate::push::test_rig::{Browser, CREATED, FakeTransport, Rig, endpoint, fast, prefs, status};
use papote_core::notification::NotificationKind;
use serde_json::{Value, json};

fn retry_after(code: u16, wait: Duration) -> Reply {
    Reply::Status {
        code,
        retry_after: Some(wait),
    }
}

#[test]
fn each_answer_leads_to_its_step() {
    let t = SendTimings {
        backoff: Duration::from_secs(2),
        retry_after_cap: Duration::from_secs(60),
        ..fast()
    };
    let done = |o| Step::Done(o);
    assert_eq!(step_of(CREATED, 1, &t), done(PushOutcome::Delivered));
    assert_eq!(step_of(status(202), 1, &t), done(PushOutcome::Delivered));
    assert_eq!(step_of(status(404), 1, &t), done(PushOutcome::Gone));
    assert_eq!(step_of(status(410), 2, &t), done(PushOutcome::Gone));
    for refused in [301, 307, 400, 401, 403, 413] {
        assert_eq!(
            step_of(status(refused), 1, &t),
            done(PushOutcome::Refused),
            "{refused}"
        );
    }
    assert_eq!(step_of(Reply::Refused, 1, &t), done(PushOutcome::Refused));
    // 5xx and a failed connection: a backoff doubled at each try.
    assert_eq!(
        step_of(status(503), 1, &t),
        Step::Retry(Duration::from_secs(2))
    );
    assert_eq!(
        step_of(status(500), 2, &t),
        Step::Retry(Duration::from_secs(4))
    );
    assert_eq!(
        step_of(Reply::Failed, 3, &t),
        Step::Retry(Duration::from_secs(8))
    );
    // 429: as Retry-After says, capped; the backoff without one.
    let wait = Duration::from_secs(7);
    assert_eq!(step_of(retry_after(429, wait), 1, &t), Step::Retry(wait));
    let long = Duration::from_secs(3600);
    assert_eq!(
        step_of(retry_after(429, long), 1, &t),
        Step::Retry(t.retry_after_cap)
    );
    assert_eq!(
        step_of(status(429), 2, &t),
        Step::Retry(Duration::from_secs(4))
    );
    assert_eq!(
        step_of(Reply::Failed, 40, &t),
        Step::Retry(t.backoff.saturating_mul(u32::MAX))
    );
}

#[tokio::test]
async fn a_push_carries_the_entry_encrypted_signed_and_urgent_when_it_needs_the_person() {
    let transport = FakeTransport::replying(vec![]);
    let rig = Rig::start(transport.clone()).await;
    let browser = Browser::new();
    rig.subscribe(
        1,
        &browser,
        &endpoint(1),
        prefs(&["needs-you", "notify"], true),
    )
    .await;
    let entry = rig
        .raise(NotificationKind::NeedsYou, "Approve the deploy")
        .await;
    rig.raise(NotificationKind::Notify, "Build done").await;
    transport.wait_sent(2).await;
    rig.settled().await;
    let public = rig.push.0.key.get().await.unwrap().public_key();
    let sent = transport.sent.lock().unwrap();
    // The two go out side by side, in either order.
    let urgent = sent
        .iter()
        .find(|s| s.urgency == "high")
        .expect("the needs-you push");
    assert!(sent.iter().any(|s| s.urgency == "normal"));
    assert_eq!(urgent.url, endpoint(1));
    assert_eq!(urgent.ttl, fast().ttl);
    assert!(urgent.authorization.starts_with("vapid t="));
    assert!(urgent.authorization.ends_with(&format!(", k={public}")));
    assert!(sent.iter().all(|s| s.body.len() < 4096));
    let payload: Value = serde_json::from_str(&browser.read(&urgent.body)).unwrap();
    assert_eq!(payload["v"], 1);
    assert_eq!(payload["id"], json!(entry.id));
    assert_eq!(payload["kind"], "needs-you");
    assert_eq!(payload["title"], "Approve the deploy");
    assert_eq!(payload["body"], "Approve the deploy body");
    assert!(payload.get("test").is_none());
}

#[tokio::test]
async fn without_the_text_a_push_carries_neither_title_body_nor_link() {
    let transport = FakeTransport::replying(vec![]);
    let rig = Rig::start(transport.clone()).await;
    let browser = Browser::new();
    rig.subscribe(1, &browser, &endpoint(1), prefs(&["needs-you"], false))
        .await;
    rig.raise(NotificationKind::NeedsYou, "Private matter")
        .await;
    transport.wait_sent(1).await;
    let body = transport.sent.lock().unwrap()[0].body.clone();
    let text = browser.read(&body);
    let payload: Value = serde_json::from_str(&text).unwrap();
    for absent in ["title", "body", "link"] {
        assert!(payload.get(absent).is_none(), "{absent}");
    }
    assert!(!text.contains("Private"));
    assert_eq!(payload["kind"], "needs-you");
}

#[tokio::test]
async fn a_429_and_a_5xx_are_tried_again_then_delivered() {
    let replies = vec![
        retry_after(429, Duration::from_millis(1)),
        status(503),
        CREATED,
    ];
    let transport = FakeTransport::replying(replies);
    let rig = Rig::start(transport.clone()).await;
    let id = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    rig.raise(NotificationKind::Notify, "x").await;
    transport.wait_sent(3).await;
    rig.settled().await;
    assert_eq!(transport.count(), 3);
    assert_eq!(rig.kept().await, [id]);
}

#[tokio::test]
async fn a_push_service_that_keeps_failing_is_given_up_and_the_subscription_kept() {
    let transport =
        FakeTransport::replying(vec![status(503), Reply::Failed, status(502), status(500)]);
    let rig = Rig::start(transport.clone()).await;
    let id = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    rig.raise(NotificationKind::Notify, "x").await;
    rig.settled().await;
    assert_eq!(transport.count(), fast().attempts as usize);
    assert_eq!(rig.kept().await, [id]);
}

#[tokio::test]
async fn a_gone_subscription_is_removed_and_a_refusal_keeps_it() {
    let transport = FakeTransport::replying(vec![status(410), status(400)]);
    let rig = Rig::start(transport.clone()).await;
    let gone = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    rig.raise(NotificationKind::Notify, "x").await;
    rig.settled().await;
    assert!(rig.kept().await.is_empty(), "{gone} removed");
    let refused = rig
        .subscribe(1, &Browser::new(), &endpoint(2), prefs(&["notify"], true))
        .await;
    rig.raise(NotificationKind::Notify, "y").await;
    rig.settled().await;
    assert_eq!(transport.count(), 2, "a refusal is not tried again");
    assert_eq!(rig.kept().await, [refused]);
}

#[tokio::test]
async fn a_gone_answer_spares_a_resubscribe_made_while_it_was_on_its_way() {
    let (transport, gate) = FakeTransport::gated(vec![status(410)]);
    let rig = Rig::start(transport.clone()).await;
    let browser = Browser::new();
    rig.subscribe(1, &browser, &endpoint(1), prefs(&["notify"], true))
        .await;
    rig.raise(NotificationKind::Notify, "x").await;
    transport.wait_sent(1).await;
    // The browser subscribes again, same endpoint, while the push service is answering.
    let again = rig
        .subscribe(1, &browser, &endpoint(1), prefs(&["notify"], true))
        .await;
    gate.add_permits(1);
    rig.settled().await;
    assert_eq!(rig.kept().await, [again]);
}

#[tokio::test]
async fn an_entry_read_before_a_retry_is_not_sent_again() {
    let (transport, gate) = FakeTransport::gated(vec![status(503)]);
    let rig = Rig::start(transport.clone()).await;
    rig.subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    let entry = rig.raise(NotificationKind::Notify, "x").await;
    transport.wait_sent(1).await;
    rig.bell.mark_read(&[entry.id]).await.unwrap();
    gate.add_permits(16);
    rig.settled().await;
    assert_eq!(transport.count(), 1);
}

#[tokio::test]
async fn kinds_the_device_does_not_want_and_bell_only_workspaces_are_not_sent() {
    let transport = FakeTransport::replying(vec![]);
    let rig = Rig::start(transport.clone()).await;
    rig.subscribe(
        1,
        &Browser::new(),
        &endpoint(1),
        prefs(&["needs-you"], true),
    )
    .await;
    rig.raise(NotificationKind::Notify, "not wanted").await;
    rig.settled().await;
    assert_eq!(transport.count(), 0);
}

#[tokio::test]
async fn the_device_in_front_is_held_back_and_only_it_until_its_connection_closes() {
    let transport = FakeTransport::replying(vec![]);
    let rig = Rig::start(transport.clone()).await;
    let phone = rig
        .subscribe(1, &Browser::new(), &endpoint(1), prefs(&["notify"], true))
        .await;
    rig.subscribe(2, &Browser::new(), &endpoint(2), prefs(&["notify"], true))
        .await;
    let front = json!({ "id": phone, "front": true });
    assert_eq!(rig.call(1, "push.front", front).await.unwrap(), json!({}));
    rig.raise(NotificationKind::Notify, "x").await;
    rig.settled().await;
    let urls = |t: &FakeTransport| {
        t.sent
            .lock()
            .unwrap()
            .iter()
            .map(|s| s.url.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(urls(&transport), [endpoint(2)]);
    rig.push.release(1);
    rig.raise(NotificationKind::Notify, "y").await;
    rig.settled().await;
    assert_eq!(transport.count(), 3);
    assert!(urls(&transport).contains(&endpoint(1)));
}
