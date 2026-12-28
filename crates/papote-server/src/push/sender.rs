//! The background sender: takes each new bell entry from the queue, finds the subscriptions
//! the rules let it through to, and sends to them a few at a time ([`MAX_SENDS`]). Before each
//! try, retries included, it checks again that the subscription is kept, the entry neither read
//! nor settled, the device not in front, and its preferences still letting the entry through.
//!
//! A push service's answer decides what comes next ([`step_of`]): 2xx delivered; 404 or 410 the
//! subscription is gone and its row removed, but only while it still has the endpoint that was
//! sent to (a resubscribe meanwhile survives); 429 waits as `Retry-After` says (capped); 5xx and
//! a failed connection wait with a growing backoff; any other answer (a redirect, which is not
//! followed, a 4xx) is a refusal. A log line names the push service's host and the opaque id,
//! never the endpoint.

use super::endpoint::host_of;
use super::transport::{PushRequest, Reply};
use super::wire::{PushOutcome, PushPayload};
use super::{Inner, payload, rules};
use papote_core::ids::PushSubscriptionId;
use papote_core::notification::{Notification, NotificationKind};
use papote_core::push::PushSubscription;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;

/// Most pushes on their way at once.
pub const MAX_SENDS: usize = 8;

/// How long a VAPID JWT is valid for: under the 12 hours a push service may require at most.
const JWT_LIFE_SECS: i64 = 12 * 60 * 60 - 60;

/// Tries, waits and deadlines of the sender.
#[derive(Debug, Clone)]
pub struct SendTimings {
    /// Tries of one push, the first included.
    pub attempts: u32,
    /// The wait before the second try; doubled before each next one.
    pub backoff: Duration,
    /// The longest wait a `Retry-After` is followed for.
    pub retry_after_cap: Duration,
    /// Connecting, the name's resolution included.
    pub connect: Duration,
    /// One request whole, its answer read.
    pub deadline: Duration,
    /// `TTL`: how long a push service keeps a push for a device that is away, in seconds.
    pub ttl: u32,
    /// The shortest time between two `push.test` of one subscription.
    pub test_gap: Duration,
}

impl Default for SendTimings {
    fn default() -> Self {
        Self {
            attempts: 3,
            backoff: Duration::from_secs(2),
            retry_after_cap: Duration::from_secs(60),
            connect: Duration::from_secs(10),
            deadline: Duration::from_secs(20),
            // Six hours: a phone off for a while still hears; one off for days does not.
            ttl: 6 * 60 * 60,
            test_gap: Duration::from_secs(10),
        }
    }
}

/// What one answer leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Done, with this outcome.
    Done(PushOutcome),
    /// Try again after this wait.
    Retry(Duration),
}

/// What `reply` to the try number `attempt` (from 1) leads to.
pub fn step_of(reply: Reply, attempt: u32, t: &SendTimings) -> Step {
    let backoff = t
        .backoff
        .saturating_mul(2u32.saturating_pow(attempt.saturating_sub(1)));
    match reply {
        Reply::Status {
            code: 200..=299, ..
        } => Step::Done(PushOutcome::Delivered),
        Reply::Status {
            code: 404 | 410, ..
        } => Step::Done(PushOutcome::Gone),
        Reply::Status {
            code: 429,
            retry_after,
        } => Step::Retry(retry_after.unwrap_or(backoff).min(t.retry_after_cap)),
        Reply::Status {
            code: 500..=599, ..
        }
        | Reply::Failed => Step::Retry(backoff),
        Reply::Status { .. } | Reply::Refused => Step::Done(PushOutcome::Refused),
    }
}

/// Takes the queue's entries until it closes or the service is gone.
pub(super) async fn run(weak: Weak<Inner>, mut inbox: mpsc::Receiver<Notification>) {
    let permits = Arc::new(Semaphore::new(MAX_SENDS));
    let mut sends = JoinSet::new();
    while let Some(entry) = inbox.recv().await {
        let Some(inner) = weak.upgrade() else { break };
        while sends.try_join_next().is_some() {}
        let subs = match inner.store.push_subscriptions().await {
            Ok(subs) => subs,
            Err(e) => {
                inner.logs.log("push list failed", || {
                    format!("papote-server: push: the subscriptions cannot be read: {e}")
                });
                Vec::new()
            }
        };
        let (now, instant) = (inner.clock.now(), tokio::time::Instant::now());
        for sub in subs {
            if !rules::wants(&entry, &sub.prefs, now) || inner.devices.is_front(&sub.id, instant) {
                continue;
            }
            // Waits here while MAX_SENDS are on their way: the queue fills meanwhile.
            let Ok(permit) = permits.clone().acquire_owned().await else {
                break;
            };
            inner.pending.hold(&entry.id);
            let (inner, entry) = (inner.clone(), entry.clone());
            sends.spawn(async move {
                deliver(&inner, &entry, &sub.id).await;
                inner.pending.release(&entry.id);
                drop(permit);
            });
        }
        inner.pending.release(&entry.id);
    }
}

/// Sends `entry` to the subscription `id`, trying again as its push service's answers say.
async fn deliver(inner: &Inner, entry: &Notification, id: &PushSubscriptionId) -> PushOutcome {
    let mut name: Option<Option<String>> = None;
    let attempts = inner.timings.attempts.max(1);
    for attempt in 1..=attempts {
        let sub = match inner.store.push_subscription(id).await {
            Ok(Some(sub)) => sub,
            Ok(None) => return PushOutcome::Gone,
            // A failed read is not a removal: nothing is sent, nothing is removed.
            Err(_) => return PushOutcome::Unreachable,
        };
        let held = inner.pending.is_done(&entry.id)
            || inner.devices.is_front(id, tokio::time::Instant::now())
            || !rules::wants(entry, &sub.prefs, inner.clock.now());
        if held {
            return PushOutcome::Refused;
        }
        if name.is_none() {
            name = Some(workspace_name(inner, entry).await);
        }
        let named = name.as_ref().and_then(|n| n.as_deref());
        let payload = payload::of_entry(entry, sub.prefs.show_text, named);
        let urgency = if entry.kind == NotificationKind::NeedsYou {
            "high"
        } else {
            "normal"
        };
        match send_once(inner, &sub, payload, urgency, attempt).await {
            Step::Done(outcome) => return outcome,
            Step::Retry(wait) if attempt < attempts => tokio::time::sleep(wait).await,
            Step::Retry(_) => {}
        }
    }
    inner.logs.log("push unreachable", || {
        format!("papote-server: push for {id}: its push service kept failing; given up")
    });
    PushOutcome::Unreachable
}

async fn workspace_name(inner: &Inner, entry: &Notification) -> Option<String> {
    let slug = entry.workspace.as_ref()?;
    inner
        .records
        .workspace(slug)
        .await
        .ok()
        .flatten()
        .map(|w| w.name)
}

/// One try of `payload` to `sub`: the endpoint checked again, the body encrypted for it, the
/// request signed; what its answer leads to, its removal or its use noted. One deadline
/// ([`SendTimings::deadline`]) covers the try whole, the signing key's read included; past it
/// the try failed (a retry, as with no answer). The store's notes after the answer are not under
/// it: an answer read in time is never lost to them.
pub(super) async fn send_once(
    inner: &Inner,
    sub: &PushSubscription,
    payload: PushPayload,
    urgency: &'static str,
    attempt: u32,
) -> Step {
    let id = &sub.id;
    let url = match inner.policy.check(&sub.endpoint) {
        Ok(url) => url,
        Err(e) => {
            inner.logs.log("push endpoint refused", || {
                format!("papote-server: push for {id} not sent: {e}")
            });
            return Step::Done(PushOutcome::Refused);
        }
    };
    let host = host_of(&url);
    let attempted = tokio::time::timeout(
        inner.timings.deadline,
        post(inner, sub, url, payload, urgency),
    );
    let reply = match attempted.await {
        Ok(Ok(reply)) => reply,
        Ok(Err(outcome)) => return Step::Done(outcome),
        Err(_) => Reply::Failed,
    };
    let step = step_of(reply, attempt, &inner.timings);
    match step {
        Step::Done(PushOutcome::Delivered) => {
            let _ = inner
                .store
                .touch_push_subscription(id, inner.clock.now())
                .await;
        }
        Step::Done(PushOutcome::Gone) => {
            let removed = inner
                .store
                .delete_push_subscription_at(id, &sub.endpoint)
                .await;
            if matches!(removed, Ok(true)) {
                eprintln!("papote-server: push: {host} says {id} is gone: removed");
            }
        }
        Step::Done(PushOutcome::Refused) => inner.logs.log("push refused", || {
            format!("papote-server: push for {id} refused by {host} ({reply:?})")
        }),
        _ => {}
    }
    step
}

/// The signed, encrypted `POST` of `payload` to `url` and its answer; the outcome when it cannot
/// be made.
async fn post(
    inner: &Inner,
    sub: &PushSubscription,
    url: url::Url,
    payload: PushPayload,
    urgency: &'static str,
) -> Result<Reply, PushOutcome> {
    let (Some(transport), Some(subject)) = (inner.transport.get(), inner.subject.get()) else {
        return Err(PushOutcome::Unreachable);
    };
    let key = inner
        .key
        .get()
        .await
        .map_err(|_| PushOutcome::Unreachable)?;
    let (plain, padded) = payload::plaintext(payload).ok_or(PushOutcome::Refused)?;
    let body = super::crypto::encrypt(&plain, &sub.p256dh, &sub.auth, padded)
        .map_err(|_| PushOutcome::Refused)?;
    let expires = inner.clock.now().0 / 1000 + JWT_LIFE_SECS;
    let audience = url.origin().ascii_serialization();
    let authorization = key
        .authorization(&audience, subject, expires)
        .map_err(|_| PushOutcome::Unreachable)?;
    let request = PushRequest {
        url,
        authorization,
        ttl: inner.timings.ttl,
        urgency,
        body,
    };
    Ok(transport.post(request).await)
}

#[cfg(test)]
#[path = "sender_tests.rs"]
mod tests;
