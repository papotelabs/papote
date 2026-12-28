//! The `push.*` methods ([`super::wire`] holds their contract).

use super::devices::Tie;
use super::wire::{
    PushFrontParams, PushIdParams, PushOutcome, PushRefusal, PushRefusalData, PushStatus,
    PushSubscribeParams, PushSubscribeResult, PushTestResult, PushUnsubscribeResult,
    PushUpdatePrefsParams, PushUpdatePrefsResult,
};
use super::{Inner, Phase, Push, crypto, endpoint::EndpointRefusal, payload, rules, sender};
use crate::hub::ConnId;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use base64::Engine;
use papote_core::ids::PushSubscriptionId;
use papote_core::notification::NotificationKind;
use papote_core::push::{MAX_PREF_WORKSPACES, MAX_SUBSCRIPTIONS, PushPrefs, PushSubscription};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

/// How long a method waits for push to finish starting.
const START_WAIT: Duration = Duration::from_secs(10);

/// Most kinds a [`PushPrefs`] lists (each kind once at most).
const MAX_KINDS: usize = 16;

/// Most characters of a key as base64url.
const MAX_KEY_TEXT: usize = 128;

/// Most `push.test` records kept for the rate limit.
const MAX_TESTS: usize = 64;

fn refused(code: i32, reason: PushRefusal, host: Option<String>) -> RpcError {
    let message = match (&reason, &host) {
        (PushRefusal::UnknownPushService, Some(host)) => {
            format!("this browser's push service ({host}) is not one Papote knows")
        }
        _ => format!("push is refused: {}", reason_text(reason)),
    };
    RpcError {
        code,
        message,
        data: serde_json::to_value(PushRefusalData { reason, host }).ok(),
    }
}

fn reason_text(reason: PushRefusal) -> &'static str {
    match reason {
        PushRefusal::NotRemote => "this server is not a remote backend",
        PushRefusal::NoHttpsOrigin => "the server's public origin is not https",
        PushRefusal::SecretStoreLocked => "the secret store is locked",
        PushRefusal::SecretStoreUnavailable => "the secret store is not available",
        PushRefusal::StoreUnavailable => "the subscriptions cannot be read",
        PushRefusal::UnknownPushService => "this browser's push service is not one Papote knows",
        PushRefusal::BadEndpoint => "the push endpoint is not one Papote sends to",
        PushRefusal::BadKeys => "the browser's push keys are not valid",
        PushRefusal::SessionEnded => "the session ended",
    }
}

fn invalid(why: &str) -> RpcError {
    RpcError::new(codes::INVALID_PARAMS, why.to_owned())
}

/// Checks `prefs` against their bounds and this server's time zones.
fn check_prefs(prefs: &PushPrefs) -> Result<(), RpcError> {
    let kinds: HashSet<&NotificationKind> = prefs.kinds.iter().collect();
    if prefs.kinds.len() > MAX_KINDS || kinds.len() != prefs.kinds.len() {
        return Err(invalid("prefs.kinds lists a kind twice"));
    }
    if prefs.workspaces.len() > MAX_PREF_WORKSPACES {
        return Err(invalid("prefs.workspaces names too many workspaces"));
    }
    if prefs.dnd_until.is_some_and(|t| t.0 < 0) {
        return Err(invalid("prefs.dndUntil is before 1970"));
    }
    if !rules::known_time_zone(&prefs.time_zone) {
        return Err(invalid(
            "prefs.timeZone is not a time zone this server knows",
        ));
    }
    Ok(())
}

/// A key sent as base64url, `len` bytes long.
fn key_bytes(text: &str, len: usize) -> Result<Vec<u8>, RpcError> {
    let bad = || refused(codes::INVALID_PARAMS, PushRefusal::BadKeys, None);
    if text.len() > MAX_KEY_TEXT {
        return Err(bad());
    }
    let bytes = crypto::B64.decode(text).map_err(|_| bad())?;
    if bytes.len() != len {
        return Err(bad());
    }
    Ok(bytes)
}

impl Push {
    /// `push.*` methods; `None` for another method.
    pub(crate) async fn call(
        &self,
        conn: ConnId,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "push.status" => to_json(self.status().await),
            "push.subscribe" => self.subscribe(conn, params).await,
            "push.updatePrefs" => self.update_prefs(conn, params).await,
            "push.unsubscribe" => self.unsubscribe(params).await,
            "push.test" => self.test(params).await,
            "push.front" => self.front(conn, params).await,
            _ => return None,
        })
    }

    /// Waits for push to have started: why not when it is off.
    pub(super) async fn started(&self) -> Result<(), PushRefusal> {
        let mut phase = self.0.phase.subscribe();
        let settled = tokio::time::timeout(START_WAIT, phase.wait_for(|p| *p != Phase::Starting))
            .await
            .ok()
            .and_then(Result::ok)
            .map(|p| *p);
        match settled {
            Some(Phase::Ready) => Ok(()),
            Some(Phase::Off(reason)) => Err(reason),
            _ => Err(PushRefusal::StoreUnavailable),
        }
    }

    /// [`Push::started`] as a method's refusal.
    async fn ready(&self) -> Result<(), RpcError> {
        self.started()
            .await
            .map_err(|reason| refused(codes::CONFLICT, reason, None))
    }

    async fn status(&self) -> PushStatus {
        let off = |reason| PushStatus {
            available: false,
            reason: Some(reason),
            public_key: None,
        };
        if let Err(reason) = self.started().await {
            return off(reason);
        }
        match self.0.key.get().await {
            Ok(key) => PushStatus {
                available: true,
                reason: None,
                public_key: Some(key.public_key()),
            },
            Err(reason) => off(reason),
        }
    }

    async fn subscribe(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        self.ready().await?;
        let p: PushSubscribeParams = parse_params(params)?;
        let inner = &self.0;
        if let Err(e) = inner.policy.check(&p.endpoint) {
            return Err(match e {
                EndpointRefusal::UnknownService { host } => refused(
                    codes::INVALID_PARAMS,
                    PushRefusal::UnknownPushService,
                    Some(host),
                ),
                EndpointRefusal::Malformed(_) => {
                    refused(codes::INVALID_PARAMS, PushRefusal::BadEndpoint, None)
                }
            });
        }
        let p256dh = key_bytes(&p.p256dh, 65)?;
        if !crypto::is_p256_point(&p256dh) {
            return Err(refused(codes::INVALID_PARAMS, PushRefusal::BadKeys, None));
        }
        let auth = key_bytes(&p.auth, 16)?;
        check_prefs(&p.prefs)?;
        // No subscription without the key its browser subscribed with.
        inner
            .key
            .get()
            .await
            .map_err(|r| refused(codes::CONFLICT, r, None))?;
        let sub = PushSubscription {
            id: PushSubscriptionId::generate(inner.ids.as_ref()),
            endpoint: p.endpoint,
            p256dh,
            auth,
            prefs: p.prefs,
            last_used: inner.clock.now(),
        };
        let tie = inner.devices.tie_of(conn);
        // On a task of its own: a request aborted with its session must not leave the row
        // saved but untied.
        let saving = tokio::spawn(save(self.0.clone(), sub, p.previous, tie));
        let saved = saving
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))??;
        to_json(PushSubscribeResult { id: saved })
    }

    async fn update_prefs(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        self.ready().await?;
        let p: PushUpdatePrefsParams = parse_params(params)?;
        check_prefs(&p.prefs)?;
        let inner = &self.0;
        let known = inner
            .store
            .set_push_prefs(&p.id, &p.prefs, inner.clock.now())
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        if known {
            // How an id finds its session again after a restart; never taken from another one.
            inner.devices.claim(conn, &p.id);
        }
        to_json(PushUpdatePrefsResult { known })
    }

    async fn unsubscribe(&self, params: Value) -> Result<Value, RpcError> {
        self.ready().await?;
        let p: PushIdParams = parse_params(params)?;
        let removed = self
            .0
            .store
            .delete_push_subscriptions(std::slice::from_ref(&p.id))
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        to_json(PushUnsubscribeResult {
            removed: removed > 0,
        })
    }

    async fn test(&self, params: Value) -> Result<Value, RpcError> {
        self.ready().await?;
        let p: PushIdParams = parse_params(params)?;
        let inner = &self.0;
        // Only an id that exists is counted against the rate limit: made-up ones block nothing.
        let outcome = match inner.store.push_subscription(&p.id).await {
            Ok(None) => PushOutcome::Gone,
            Ok(Some(sub)) => {
                if !self.may_test(&sub.id) {
                    return to_json(PushTestResult {
                        outcome: PushOutcome::TooSoon,
                    });
                }
                let send = sender::send_once(inner, &sub, payload::test(), "normal", 1);
                match self.until_shutdown(send).await {
                    Some(sender::Step::Done(outcome)) => outcome,
                    Some(sender::Step::Retry(_)) | None => PushOutcome::Unreachable,
                }
            }
            Err(e) => return Err(RpcError::new(codes::INTERNAL, e.to_string())),
        };
        to_json(PushTestResult { outcome })
    }

    /// `work`, dropped when push stops ([`Push::shutdown`]): a test sent from a method, outside
    /// the sender, ends with the stop as the sender's pushes do. `None` when it was dropped.
    async fn until_shutdown<F: std::future::Future>(&self, work: F) -> Option<F::Output> {
        let mut phase = self.0.phase.subscribe();
        tokio::select! {
            out = work => Some(out),
            _ = phase.wait_for(|p| matches!(p, Phase::Off(_))) => None,
        }
    }

    /// Whether a test of `id`, a kept subscription, may go now (none in the last
    /// [`super::SendTimings::test_gap`]).
    fn may_test(&self, id: &PushSubscriptionId) -> bool {
        let inner = &self.0;
        let now = tokio::time::Instant::now();
        let gap = inner.timings.test_gap;
        let mut tests = inner.tests.lock().unwrap_or_else(PoisonError::into_inner);
        tests.retain(|_, at| now.saturating_duration_since(*at) < gap);
        if tests.contains_key(id) || tests.len() >= MAX_TESTS {
            return false;
        }
        tests.insert(id.clone(), now);
        true
    }

    async fn front(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        self.ready().await?;
        let p: PushFrontParams = parse_params(params)?;
        let inner = &self.0;
        inner
            .devices
            .set_front(conn, &p.id, p.front, tokio::time::Instant::now());
        inner.devices.claim(conn, &p.id);
        Ok(json!({}))
    }
}

/// Saves `sub` and ties it to the session of `tie`; when that session signed out before the
/// tie, the row just saved is removed again.
async fn save(
    inner: Arc<Inner>,
    sub: PushSubscription,
    previous: Option<PushSubscriptionId>,
    tie: Option<Arc<Tie>>,
) -> Result<PushSubscriptionId, RpcError> {
    let ended = || refused(codes::CONFLICT, PushRefusal::SessionEnded, None);
    if tie.as_ref().is_some_and(|t| t.ended()) {
        return Err(ended());
    }
    let id = sub.id.clone();
    inner
        .store
        .save_push_subscription(&sub, previous.as_ref(), MAX_SUBSCRIPTIONS)
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
    if tie.is_some_and(|t| !t.add(&id)) {
        let _ = inner
            .store
            .delete_push_subscriptions(std::slice::from_ref(&id))
            .await;
        return Err(ended());
    }
    let host = url::Url::parse(&sub.endpoint)
        .map(|u| super::endpoint::host_of(&u))
        .unwrap_or_default();
    eprintln!("papote-server: push: {id} saved for {host}");
    Ok(id)
}

#[cfg(test)]
#[path = "methods_tests.rs"]
mod tests;
