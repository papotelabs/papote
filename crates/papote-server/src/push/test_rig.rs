//! The push tests' rig: a push service over SQLite in memory, sending through a fake
//! transport that records each push (and can hang, or hold each one until let go), a browser's
//! keys to read what it got, and waits on conditions, never on a fixed time.

use super::transport::{PushRequest, PushTransport, Reply};
use super::*;
use aws_lc_rs::agreement;
use papote_core::fakes::{CountingIds, FakeClock, RecordingSink};
use papote_core::notification::{NewNotification, NotificationKind, Notifications};
use papote_core::push::PushSubscription;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::secret_store::{SecretKey, SecretStoreError, SecretStoreStatus, SecretText};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Semaphore;

/// How long a wait on a condition may take before the test fails.
pub(crate) const WAIT: Duration = Duration::from_secs(10);

/// A push the fake transport was given.
pub(crate) struct Sent {
    pub url: String,
    pub urgency: &'static str,
    pub ttl: u32,
    pub authorization: String,
    pub body: Vec<u8>,
}

/// Answers each push with the next reply given (201 when none is left).
pub(crate) struct FakeTransport {
    replies: Mutex<VecDeque<Reply>>,
    pub sent: Mutex<Vec<Sent>>,
    count: watch::Sender<usize>,
    hang: AtomicBool,
    gate: Option<Arc<Semaphore>>,
}

pub(crate) const CREATED: Reply = Reply::Status {
    code: 201,
    retry_after: None,
};

pub(crate) fn status(code: u16) -> Reply {
    Reply::Status {
        code,
        retry_after: None,
    }
}

impl FakeTransport {
    fn make(replies: Vec<Reply>, hang: bool, gate: Option<Arc<Semaphore>>) -> Arc<Self> {
        Arc::new(Self {
            replies: Mutex::new(replies.into()),
            sent: Mutex::default(),
            count: watch::Sender::new(0),
            hang: AtomicBool::new(hang),
            gate,
        })
    }

    pub(crate) fn replying(replies: Vec<Reply>) -> Arc<Self> {
        Self::make(replies, false, None)
    }

    /// Takes each push and never answers.
    pub(crate) fn hanging() -> Arc<Self> {
        Self::make(Vec::new(), true, None)
    }

    /// Holds each push until the returned gate is given a permit.
    pub(crate) fn gated(replies: Vec<Reply>) -> (Arc<Self>, Arc<Semaphore>) {
        let gate = Arc::new(Semaphore::new(0));
        (Self::make(replies, false, Some(gate.clone())), gate)
    }

    pub(crate) fn count(&self) -> usize {
        *self.count.borrow()
    }

    /// Waits until `n` pushes were posted.
    pub(crate) async fn wait_sent(&self, n: usize) {
        let mut seen = self.count.subscribe();
        tokio::time::timeout(WAIT, seen.wait_for(|c| *c >= n))
            .await
            .expect("the pushes were posted")
            .expect("the transport is alive");
    }
}

#[async_trait::async_trait]
impl PushTransport for FakeTransport {
    async fn post(&self, request: PushRequest) -> Reply {
        self.sent.lock().unwrap().push(Sent {
            url: request.url.to_string(),
            urgency: request.urgency,
            ttl: request.ttl,
            authorization: request.authorization,
            body: request.body,
        });
        self.count.send_modify(|c| *c += 1);
        if self.hang.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        if let Some(gate) = &self.gate {
            gate.acquire().await.expect("the gate is open").forget();
        }
        self.replies.lock().unwrap().pop_front().unwrap_or(CREATED)
    }
}

/// A browser's push keys, to subscribe and to read what it was sent.
pub(crate) struct Browser {
    private: agreement::PrivateKey,
    public: Vec<u8>,
    auth: [u8; 16],
}

impl Browser {
    pub(crate) fn new() -> Self {
        let private = agreement::PrivateKey::generate(&agreement::ECDH_P256).unwrap();
        let public = private.compute_public_key().unwrap().as_ref().to_vec();
        let auth: [u8; 16] = aws_lc_rs::rand::generate(&aws_lc_rs::rand::SystemRandom::new())
            .unwrap()
            .expose();
        Self {
            private,
            public,
            auth,
        }
    }

    pub(crate) fn params(&self, endpoint: &str, prefs: Value) -> Value {
        use base64::Engine;
        json!({
            "endpoint": endpoint,
            "p256dh": crypto::B64.encode(&self.public),
            "auth": crypto::B64.encode(self.auth),
            "prefs": prefs,
        })
    }

    /// A subscription of this browser as the store keeps it, letting `kinds` through.
    pub(crate) fn subscription(&self, id: &str, endpoint: &str) -> PushSubscription {
        let prefs = serde_json::from_value(prefs(&["notify"], true)).unwrap();
        PushSubscription {
            id: PushSubscriptionId::parse(id).unwrap(),
            endpoint: endpoint.to_owned(),
            p256dh: self.public.clone(),
            auth: self.auth.to_vec(),
            prefs,
            last_used: papote_core::time::Timestamp(0),
        }
    }

    /// The plaintext of a push, as text.
    pub(crate) fn read(&self, body: &[u8]) -> String {
        let plain = crypto::decrypt(body, &self.private, &self.auth).expect("it decrypts");
        String::from_utf8(plain).unwrap()
    }
}

/// Preferences letting `kinds` through, the text shown or not.
pub(crate) fn prefs(kinds: &[&str], show_text: bool) -> Value {
    json!({ "kinds": kinds, "showText": show_text, "nightly": false, "timeZone": "UTC" })
}

/// Tries and waits short enough for a test.
pub(crate) fn fast() -> SendTimings {
    SendTimings {
        attempts: 3,
        backoff: Duration::from_millis(1),
        retry_after_cap: Duration::from_millis(5),
        connect: Duration::from_secs(1),
        deadline: Duration::from_secs(1),
        ttl: 3600,
        test_gap: Duration::from_secs(600),
    }
}

pub(crate) struct Rig {
    pub push: Push,
    pub store: Arc<SqliteStore>,
    pub sessions: Arc<Sessions>,
    pub bell: Notifications,
    pub hub: Arc<RecordingSink>,
    pub secrets: Arc<MemorySecretStore>,
}

impl Rig {
    pub(crate) async fn start(transport: Arc<FakeTransport>) -> Self {
        let store = Arc::new(SqliteStore::open_in_memory().unwrap());
        Self::on(store.clone(), store, transport, "fp").await
    }

    /// Over `records`, its subscriptions in `subs`, the access key's fingerprint `fingerprint`.
    pub(crate) async fn on(
        records: Arc<SqliteStore>,
        subs: Arc<dyn PushStore>,
        transport: Arc<FakeTransport>,
        fingerprint: &str,
    ) -> Self {
        Self::with_sessions(
            records,
            subs,
            transport,
            fingerprint,
            Arc::new(Sessions::default()),
        )
        .await
    }

    /// As [`Rig::start`], with `timings`.
    pub(crate) async fn with_timings(transport: Arc<FakeTransport>, timings: SendTimings) -> Self {
        let store = Arc::new(SqliteStore::open_in_memory().unwrap());
        let sessions = Arc::new(Sessions::default());
        Self::build(store.clone(), store, transport, "fp", sessions, timings).await
    }

    /// As [`Rig::on`], its sign-outs told by `sessions`.
    pub(crate) async fn with_sessions(
        records: Arc<SqliteStore>,
        subs: Arc<dyn PushStore>,
        transport: Arc<FakeTransport>,
        fingerprint: &str,
        sessions: Arc<Sessions>,
    ) -> Self {
        Self::build(records, subs, transport, fingerprint, sessions, fast()).await
    }

    async fn build(
        records: Arc<SqliteStore>,
        subs: Arc<dyn PushStore>,
        transport: Arc<FakeTransport>,
        fingerprint: &str,
        sessions: Arc<Sessions>,
        timings: SendTimings,
    ) -> Self {
        let secrets = Arc::new(MemorySecretStore::new(true));
        let clock = Arc::new(FakeClock::default());
        let ids = Arc::new(CountingIds::default());
        let ports = PushPorts {
            store: subs,
            policy: PushPolicy::public(),
            transport: Some(transport.clone()),
            timings,
        };
        let push = Push::new(
            ports,
            secrets.clone(),
            records.clone(),
            clock.clone(),
            ids.clone(),
        );
        let public = PublicOrigin::parse("https://papote.example").unwrap();
        push.activate(&public, fingerprint.to_owned(), Some(&sessions));
        push.started().await.expect("push started");
        let hub = Arc::new(RecordingSink::default());
        let tap = Arc::new(PushTap::new(hub.clone(), push.clone()));
        let bell = Notifications::new(records.clone(), tap, clock, ids);
        Self {
            push,
            store: records,
            sessions,
            bell,
            hub,
            secrets,
        }
    }

    pub(crate) async fn call(
        &self,
        conn: ConnId,
        method: &str,
        params: Value,
    ) -> Result<Value, crate::rpc::RpcError> {
        self.push
            .call(conn, method, params)
            .await
            .expect("a push method")
    }

    pub(crate) async fn subscribe(
        &self,
        conn: ConnId,
        browser: &Browser,
        endpoint: &str,
        prefs: Value,
    ) -> PushSubscriptionId {
        let answer = self
            .call(conn, "push.subscribe", browser.params(endpoint, prefs))
            .await
            .expect("subscribed");
        serde_json::from_value(answer["id"].clone()).unwrap()
    }

    pub(crate) async fn raise(&self, kind: NotificationKind, title: &str) -> Notification {
        let mut new = NewNotification::new(kind, title);
        new.body = Some(format!("{title} body"));
        self.bell.raise(new).await.unwrap()
    }

    /// Waits until the sender holds no entry: every push of them done.
    pub(crate) async fn settled(&self) {
        tokio::time::timeout(WAIT, async {
            while !self.push.0.pending.map().is_empty() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .expect("the sender finished");
    }

    pub(crate) async fn kept(&self) -> Vec<PushSubscriptionId> {
        self.store
            .push_subscriptions()
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect()
    }
}

/// A secret store that answers "not set", whose first calls of each kind (as many as given)
/// never answer, and that records each value written.
pub(crate) struct HangingSecrets {
    reads_hung: std::sync::atomic::AtomicUsize,
    writes_hung: std::sync::atomic::AtomicUsize,
    pub written: Mutex<Vec<SecretText>>,
}

impl HangingSecrets {
    pub(crate) fn new(reads: usize, writes: usize) -> Self {
        Self {
            reads_hung: reads.into(),
            writes_hung: writes.into(),
            written: Mutex::default(),
        }
    }

    /// Whether this call hangs, counting it.
    fn hangs(left: &std::sync::atomic::AtomicUsize) -> bool {
        left.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
    }
}

#[async_trait::async_trait]
impl SecretStore for HangingSecrets {
    async fn status(&self) -> SecretStoreStatus {
        papote_core::secret_store::NoStore.status().await
    }
    async fn get(&self, _: &SecretKey) -> Result<Option<SecretText>, SecretStoreError> {
        if Self::hangs(&self.reads_hung) {
            std::future::pending::<()>().await;
        }
        Ok(None)
    }
    async fn put(&self, _: &SecretKey, v: Option<&SecretText>) -> Result<(), SecretStoreError> {
        if let Some(v) = v {
            self.written.lock().unwrap().push(v.clone());
        }
        if Self::hangs(&self.writes_hung) {
            std::future::pending::<()>().await;
        }
        Ok(())
    }
    async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError> {
        Ok(Vec::new())
    }
    async fn unlock(&self, _: &SecretText) -> Result<(), SecretStoreError> {
        Ok(())
    }
    async fn lock(&self) -> Result<(), SecretStoreError> {
        Ok(())
    }
    async fn set_password(
        &self,
        _: Option<&SecretText>,
        _: &SecretText,
    ) -> Result<(), SecretStoreError> {
        Ok(())
    }
    async fn use_vault(&self, _: Option<&SecretText>) -> Result<(), SecretStoreError> {
        Ok(())
    }
}

/// Waits until `check` answers true.
pub(crate) async fn wait_until<F, Fut>(check: F)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    tokio::time::timeout(WAIT, async {
        while !check().await {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("the condition came true");
}

/// An endpoint of the known push service, numbered.
pub(crate) fn endpoint(n: u32) -> String {
    format!("https://fcm.googleapis.com/fcm/send/device-{n}")
}
