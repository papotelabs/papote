//! Web Push for a remote backend's browsers (the core's rules: [`papote_core::push`]): a phone
//! with Papote closed or locked still hears of what needs the person.
//!
//! Every new bell entry passes the bell's sink ([`PushTap`]), whichever kind raised it, and is
//! handed to a background sender over a bounded queue: the entry is never delayed or failed by
//! it, and when the queue is full the alert is dropped with one throttled log line. The sender
//! sends to each subscription the rules let through ([`rules`]), a few at a time, checking again
//! before each try that the subscription is still kept, the entry neither read nor settled, the
//! device not in front and its preferences still letting it through.
//!
//! Push exists only once a front door with a public origin serves ([`Push::activate`]): `https`,
//! or `http` on this machine (tests, a preview). The local sidecar's `push.status` answers
//! `not-remote`, its other `push.*` are refused, and it makes no key and no HTTP client. At
//! activation a changed access key drops every subscription before anything is sent; a session
//! that signs out takes the subscriptions it saved with it ([`devices`]).

pub mod crypto;
mod devices;
pub mod endpoint;
mod key;
mod methods;
pub mod payload;
pub mod rules;
mod sender;
mod tap;
pub mod transport;
pub mod wire;

pub use devices::FRONT_LEASE;
pub use endpoint::PushPolicy;
pub use sender::SendTimings;
pub(crate) use tap::PushTap;

use crate::hub::ConnId;
use crate::log_throttle::{LOG_GAP, LogThrottle};
use crate::network::PublicOrigin;
use crate::sessions::{SessionSerial, Sessions, SignedOut, system_now};
use papote_core::ids::{IdGen, NotificationId, PushSubscriptionId};
use papote_core::notification::Notification;
use papote_core::push::PushStore;
use papote_core::secret_store::SecretStore;
use papote_core::store::Store;
use papote_core::time::Clock;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use transport::{HttpTransport, PushTransport};
use wire::PushRefusal;

/// The label of the access key's fingerprint ([`crate::auth::Token`]): what tells a changed key.
pub const KEY_LABEL: &[u8] = b"papote web push: access key v1";

/// Most entries waiting for the sender; past it an alert is dropped.
pub const QUEUE: usize = 256;

/// What the push service is built from: a port of [`crate::Stores`].
pub struct PushPorts {
    /// Where the subscriptions are kept.
    pub store: Arc<dyn PushStore>,
    /// The endpoints it sends to: [`PushPolicy::public`] but in tests.
    pub policy: PushPolicy,
    /// How pushes are sent; `None`: the real dial, made at activation.
    pub transport: Option<Arc<dyn PushTransport>>,
    /// Its tries and deadlines.
    pub timings: SendTimings,
}

impl PushPorts {
    /// Over `store`, to the known push services, by the real dial.
    pub fn new(store: Arc<dyn PushStore>) -> Self {
        Self {
            store,
            policy: PushPolicy::public(),
            transport: None,
            timings: SendTimings::default(),
        }
    }
}

/// Where push stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Off(PushRefusal),
    Starting,
    Ready,
}

/// The entries the sender holds, and whether each was read or settled since.
#[derive(Default)]
struct Pending(Mutex<HashMap<NotificationId, (usize, bool)>>);

impl Pending {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<NotificationId, (usize, bool)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hold(&self, id: &NotificationId) {
        self.map().entry(id.clone()).or_insert((0, false)).0 += 1;
    }

    fn release(&self, id: &NotificationId) {
        let mut map = self.map();
        if let Some(held) = map.get_mut(id) {
            held.0 = held.0.saturating_sub(1);
            if held.0 == 0 {
                map.remove(id);
            }
        }
    }

    fn done(&self, ids: &[NotificationId]) {
        let mut map = self.map();
        for id in ids {
            if let Some(held) = map.get_mut(id) {
                held.1 = true;
            }
        }
    }

    fn is_done(&self, id: &NotificationId) -> bool {
        self.map().get(id).is_some_and(|h| h.1)
    }
}

struct Inner {
    store: Arc<dyn PushStore>,
    records: Arc<dyn Store>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    policy: PushPolicy,
    timings: SendTimings,
    key: key::KeyCell,
    devices: devices::Devices,
    pending: Pending,
    injected: Option<Arc<dyn PushTransport>>,
    transport: OnceLock<Arc<dyn PushTransport>>,
    phase: watch::Sender<Phase>,
    subject: OnceLock<String>,
    queue: mpsc::Sender<Notification>,
    inbox: Mutex<Option<mpsc::Receiver<Notification>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    tests: Mutex<HashMap<PushSubscriptionId, tokio::time::Instant>>,
    logs: LogThrottle,
}

/// The push service. Cheap to clone.
#[derive(Clone)]
pub struct Push(Arc<Inner>);

impl Push {
    /// Off until [`Push::activate`]: keeps its signing key in `secrets` and names workspaces
    /// from `records`.
    pub fn new(
        ports: PushPorts,
        secrets: Arc<dyn SecretStore>,
        records: Arc<dyn Store>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGen>,
    ) -> Self {
        let (queue, inbox) = mpsc::channel(QUEUE);
        Self(Arc::new(Inner {
            store: ports.store,
            records,
            clock,
            ids,
            policy: ports.policy,
            timings: ports.timings,
            key: key::KeyCell::new(secrets),
            devices: devices::Devices::default(),
            pending: Pending::default(),
            injected: ports.transport,
            transport: OnceLock::new(),
            phase: watch::Sender::new(Phase::Off(PushRefusal::NotRemote)),
            subject: OnceLock::new(),
            queue,
            inbox: Mutex::new(Some(inbox)),
            worker: Mutex::new(None),
            tests: Mutex::new(HashMap::new()),
            logs: LogThrottle::stderr(system_now(), LOG_GAP),
        }))
    }

    /// Push for the browsers of `public`, once: the access key's `fingerprint` checked against
    /// the kept one (all subscriptions dropped when it changed), then the sender started; the
    /// sign-outs of `sessions` remove what their sessions saved. An origin neither `https` nor
    /// on this machine leaves push off (`no-https-origin`).
    pub fn activate(
        &self,
        public: &PublicOrigin,
        fingerprint: String,
        sessions: Option<&Arc<Sessions>>,
    ) {
        let inner = &self.0;
        if *inner.phase.borrow() != Phase::Off(PushRefusal::NotRemote) {
            return;
        }
        if !public.is_https() && !on_this_machine(public) {
            inner
                .phase
                .send_replace(Phase::Off(PushRefusal::NoHttpsOrigin));
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let transport = match inner.injected.clone() {
            Some(t) => t,
            None => {
                let t = &inner.timings;
                match HttpTransport::new(inner.policy.confirmed(), t.connect, t.deadline) {
                    Ok(dial) => Arc::new(dial),
                    Err(e) => {
                        eprintln!("papote-server: push: no HTTP client ({e}); push is off");
                        inner
                            .phase
                            .send_replace(Phase::Off(PushRefusal::StoreUnavailable));
                        return;
                    }
                }
            }
        };
        let _ = inner.transport.set(transport);
        let _ = inner.subject.set(public.origin());
        if let Some(sessions) = sessions {
            let weak = Arc::downgrade(inner);
            sessions.on_sign_out(Arc::new(move |what| signed_out(&weak, what)));
            let sessions = Arc::downgrade(sessions);
            inner.devices.watch_sessions(Arc::new(move |serial| {
                sessions.upgrade().is_some_and(|s| s.is_serial_live(serial))
            }));
        }
        inner.phase.send_replace(Phase::Starting);
        let Some(inbox) = inner
            .inbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        let weak = Arc::downgrade(inner);
        let store = inner.store.clone();
        let worker = runtime.spawn(async move {
            let checked = store.check_push_key(&fingerprint).await;
            let Some(inner) = weak.upgrade() else { return };
            match checked {
                Ok(dropped) => {
                    if dropped {
                        eprintln!(
                            "papote-server: push: the access key changed since the last start: \
                             every browser's subscription was dropped"
                        );
                    }
                    inner.phase.send_replace(Phase::Ready);
                }
                Err(e) => {
                    eprintln!(
                        "papote-server: push: the subscriptions cannot be read ({e}); push is off"
                    );
                    inner
                        .phase
                        .send_replace(Phase::Off(PushRefusal::StoreUnavailable));
                    return;
                }
            }
            drop(inner);
            sender::run(weak, inbox).await;
        });
        *inner.worker.lock().unwrap_or_else(PoisonError::into_inner) = Some(worker);
    }

    /// A new bell entry: queued for the sender, never waited on. Dropped (one throttled line)
    /// when the queue is full, and silently when push is off.
    pub fn offer(&self, entry: Notification) {
        let inner = &self.0;
        if !matches!(*inner.phase.borrow(), Phase::Ready | Phase::Starting) {
            return;
        }
        let id = entry.id.clone();
        inner.pending.hold(&id);
        if let Err(e) = inner.queue.try_send(entry) {
            inner.pending.release(&id);
            if matches!(e, mpsc::error::TrySendError::Full(_)) {
                inner.logs.log("push queue full", || {
                    "papote-server: push: too many alerts at once: one was dropped".to_owned()
                });
            }
        }
    }

    /// Entries read, settled or dismissed: a push not sent yet for them is not sent.
    pub fn forget(&self, ids: &[NotificationId]) {
        self.0.pending.done(ids);
    }

    /// A connection of the front door, opened with the session `session` (`None`: the key).
    pub fn bind(&self, conn: ConnId, session: Option<SessionSerial>) {
        self.0.devices.bind(conn, session);
    }

    /// The connection closed: its `push.front` ends.
    pub fn release(&self, conn: ConnId) {
        self.0.devices.release(conn);
    }

    /// The server stops: the sender and the pushes on their way end here.
    pub fn shutdown(&self) {
        let worker = self
            .0
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(worker) = worker {
            worker.abort();
        }
        self.0
            .phase
            .send_replace(Phase::Off(PushRefusal::NotRemote));
    }
}

/// Whether the public origin's host is this machine's (an `http` one is allowed then).
fn on_this_machine(public: &PublicOrigin) -> bool {
    let host = public.host().trim_start_matches('[').trim_end_matches(']');
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

/// A sign-out: the subscriptions of the session (all of them, for every session) are removed.
fn signed_out(weak: &Weak<Inner>, what: SignedOut) {
    let Some(inner) = weak.upgrade() else { return };
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    match what {
        SignedOut::One(serial) => {
            let ids = inner.devices.sign_out(serial);
            if ids.is_empty() {
                return;
            }
            runtime.spawn(async move {
                match inner.store.delete_push_subscriptions(&ids).await {
                    Ok(n) => {
                        eprintln!("papote-server: push: {n} subscription(s) removed at a sign-out")
                    }
                    Err(e) => eprintln!(
                        "papote-server: push: a sign-out's subscriptions were not removed: {e}"
                    ),
                }
            });
        }
        SignedOut::All => {
            inner.devices.sign_out_all();
            runtime.spawn(async move {
                match inner.store.delete_all_push_subscriptions().await {
                    Ok(n) => eprintln!("papote-server: push: {n} subscription(s) removed at a sign-out everywhere"),
                    Err(e) => eprintln!("papote-server: push: the subscriptions were not removed at a sign-out everywhere: {e}"),
                }
            });
        }
    }
}

#[cfg(test)]
mod test_rig;

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
