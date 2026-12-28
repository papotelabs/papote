//! Browser sessions: what `POST /papote/session` gives in exchange for the access key, and the
//! WebSocket takes as `token.<session>`. Memory only (a restart signs the browser out), 64
//! lowercase hex characters from the system's CSPRNG, a fixed life of 12 hours (4 hours with no
//! open WebSocket and no probe ends it sooner), at most 16 live (the oldest is dropped for a new
//! one). A session value is never in a log, a `Debug` or an error.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// How long a session lives from its creation (it is not extended by use).
pub const SESSION_LIFE: Duration = Duration::from_secs(12 * 60 * 60);

/// Most sessions live at once.
pub const MAX_SESSIONS: usize = 16;

/// Length of a session value in hex characters (32 random bytes).
pub const SESSION_LEN: usize = 64;

/// A source of "now", replaceable in tests.
pub type NowFn = Arc<dyn Fn() -> Instant + Send + Sync>;

/// The real clock.
pub fn system_now() -> NowFn {
    Arc::new(Instant::now)
}

/// Compares in time that does not depend on where the first difference is (the lengths are
/// not secret: they are fixed).
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// How long a session may go with no open WebSocket and no successful `GET /papote/session`
/// before it ends (the twelve hours stay its maximum).
pub const SESSION_IDLE: Duration = Duration::from_secs(4 * 60 * 60);

/// What keeps a session from idling out.
struct Activity {
    /// WebSockets open with it.
    open: usize,
    /// The last moment one closed, or a probe succeeded, or the session was made.
    last: Instant,
}

/// A session's number in this process, in no log and no answer: what the Web Push
/// subscriptions a session saved are tied to, so its sign-out removes them, without keeping its
/// value. Counted from 1, never reused while the process runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionSerial(pub u64);

/// What a sign-out ended, as [`Sessions::on_sign_out`] hears it. An expiry or an eviction at the
/// cap is no sign-out: what was tied to the session outlives it, and the tie itself goes once
/// [`Sessions::is_serial_live`] says the session is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignedOut {
    /// `DELETE /papote/session` ended this live session.
    One(SessionSerial),
    /// `DELETE /papote/sessions` ended them all.
    All,
}

/// Told of each sign-out, after the sessions' lock is let go.
pub type SignOutHook = Arc<dyn Fn(SignedOut) + Send + Sync>;

struct Entry {
    serial: SessionSerial,
    value: String,
    created: Instant,
    activity: Arc<Mutex<Activity>>,
    /// Dropped with the entry (signed out, evicted or swept), which the watches see.
    gone: watch::Sender<()>,
}

impl Entry {
    /// Whether the session is within its twelve hours and not idle.
    fn alive(&self, now: Instant) -> bool {
        if now.saturating_duration_since(self.created) >= SESSION_LIFE {
            return false;
        }
        let a = self.activity.lock().unwrap_or_else(PoisonError::into_inner);
        a.open > 0 || now.saturating_duration_since(a.last) < SESSION_IDLE
    }

    fn left(&self, now: Instant) -> Duration {
        SESSION_LIFE.saturating_sub(now.saturating_duration_since(self.created))
    }
}

/// Counts a WebSocket as open on its session while it is held; the close starts the idle time.
struct OpenSocket {
    activity: Arc<Mutex<Activity>>,
    now: NowFn,
}

impl Drop for OpenSocket {
    fn drop(&mut self) {
        let mut a = self.activity.lock().unwrap_or_else(PoisonError::into_inner);
        a.open = a.open.saturating_sub(1);
        a.last = (self.now)();
    }
}

/// What a WebSocket opened with a session holds: it ends when the session is signed out or
/// dropped, or when its life is over. Held, it keeps the session from idling out.
pub struct SessionWatch {
    serial: SessionSerial,
    gone: watch::Receiver<()>,
    left: Duration,
    _open: Option<OpenSocket>,
}

impl fmt::Debug for SessionWatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionWatch([hidden])")
    }
}

impl SessionWatch {
    /// The session's number in this process.
    pub fn serial(&self) -> SessionSerial {
        self.serial
    }

    /// Resolves once the session is no longer live. The expiry is a timer from the moment the
    /// watch was made, so it fires with the session's own twelve hours.
    pub async fn ended(mut self) {
        tokio::select! {
            _ = self.gone.changed() => {}
            () = tokio::time::sleep(self.left) => {}
        }
    }
}

/// The live sessions.
pub struct Sessions {
    live: Mutex<Vec<Entry>>,
    now: NowFn,
    serials: std::sync::atomic::AtomicU64,
    signed_out: std::sync::OnceLock<SignOutHook>,
}

impl fmt::Debug for Sessions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sessions([hidden])")
    }
}

impl Default for Sessions {
    fn default() -> Self {
        Self::new(system_now())
    }
}

impl Sessions {
    /// A store reading time from `now`.
    pub fn new(now: NowFn) -> Self {
        Self {
            live: Mutex::new(Vec::new()),
            now,
            serials: std::sync::atomic::AtomicU64::new(1),
            signed_out: std::sync::OnceLock::new(),
        }
    }

    /// Calls `hook` at each sign-out from now on; a second hook is ignored (one server, one).
    pub fn on_sign_out(&self, hook: SignOutHook) {
        let _ = self.signed_out.set(hook);
    }

    fn tell(&self, what: SignedOut) {
        if let Some(hook) = self.signed_out.get() {
            hook(what);
        }
    }

    /// Makes a session and returns its value; the oldest goes when [`MAX_SESSIONS`] are live.
    /// `None` when the system has no random source (the caller answers 500).
    pub fn create(&self) -> Option<String> {
        let mut bytes = [0u8; SESSION_LEN / 2];
        getrandom::fill(&mut bytes).ok()?;
        let value = hex(&bytes);
        let now = (self.now)();
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.retain(|e| e.alive(now));
        while live.len() >= MAX_SESSIONS {
            live.remove(0);
        }
        let serial = SessionSerial(
            self.serials
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        live.push(Entry {
            serial,
            value: value.clone(),
            created: now,
            activity: Arc::new(Mutex::new(Activity { open: 0, last: now })),
            gone: watch::channel(()).0,
        });
        Some(value)
    }

    /// Whether `candidate` is a live session. Every live one is compared, none stops the loop.
    pub fn is_live(&self, candidate: &str) -> bool {
        let now = (self.now)();
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.iter().fold(false, |found, e| {
            (constant_time_eq(&e.value, candidate) & e.alive(now)) | found
        })
    }

    /// Whether the session numbered `serial` is live: neither signed out, evicted nor expired.
    /// What the Web Push session ties follow (`push::devices`).
    pub fn is_serial_live(&self, serial: SessionSerial) -> bool {
        let now = (self.now)();
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.iter().any(|e| e.serial == serial && e.alive(now))
    }

    /// A probe: how long `candidate` has still to live, `None` when it is not a live session. A
    /// live one counts as used, so it does not idle out. Every live one is compared, none stops
    /// the loop.
    pub fn time_left(&self, candidate: &str) -> Option<Duration> {
        let now = (self.now)();
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let mut left = None;
        for e in live.iter() {
            if constant_time_eq(&e.value, candidate) & e.alive(now) {
                let mut a = e.activity.lock().unwrap_or_else(PoisonError::into_inner);
                a.last = now;
                left = Some(e.left(now));
            }
        }
        left
    }

    /// A watch on the live session `candidate`, to close what was opened with it; `None` when it
    /// is not live. Held, it counts as an open WebSocket of the session.
    pub fn watch(&self, candidate: &str) -> Option<SessionWatch> {
        let now = (self.now)();
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found = None;
        for e in live.iter() {
            if constant_time_eq(&e.value, candidate) & e.alive(now) {
                e.activity
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .open += 1;
                found = Some(SessionWatch {
                    serial: e.serial,
                    gone: e.gone.subscribe(),
                    left: e.left(now),
                    _open: Some(OpenSocket {
                        activity: e.activity.clone(),
                        now: self.now.clone(),
                    }),
                });
            }
        }
        found
    }

    /// Ends the session `candidate`; whether it was live. A live one ended is a sign-out
    /// ([`Sessions::on_sign_out`]).
    pub fn end(&self, candidate: &str) -> bool {
        let now = (self.now)();
        let mut ended = None;
        {
            let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
            live.retain(|e| {
                let same = constant_time_eq(&e.value, candidate);
                if same && e.alive(now) {
                    ended = Some(e.serial);
                }
                !same
            });
        }
        if let Some(serial) = ended {
            self.tell(SignedOut::One(serial));
        }
        ended.is_some()
    }

    /// Ends every session, closing their WebSockets; how many were live. A sign-out of all
    /// ([`Sessions::on_sign_out`]).
    pub fn end_all(&self) -> usize {
        let now = (self.now)();
        let ended = {
            let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
            let ended = live.iter().filter(|e| e.alive(now)).count();
            live.clear();
            ended
        };
        self.tell(SignedOut::All);
        ended
    }

    /// How many sessions are kept (expired ones not yet removed count).
    pub fn len(&self) -> usize {
        self.live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Whether none is kept.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 15)]));
    }
    out
}

/// Whether `text` has the shape of a session value (64 lowercase hex).
pub fn looks_like_session(text: &str) -> bool {
    text.len() == SESSION_LEN
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A clock the tests move by hand.
#[cfg(test)]
pub(crate) mod test_clock {
    use super::NowFn;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    /// Starts at the real now; [`TestClock::advance`] moves it.
    #[derive(Clone)]
    pub(crate) struct TestClock {
        base: Instant,
        millis: Arc<AtomicU64>,
    }

    impl TestClock {
        pub(crate) fn new() -> Self {
            Self {
                base: Instant::now(),
                millis: Arc::default(),
            }
        }

        pub(crate) fn advance(&self, by: Duration) {
            let ms = u64::try_from(by.as_millis()).unwrap_or(u64::MAX);
            self.millis.fetch_add(ms, Ordering::SeqCst);
        }

        pub(crate) fn now_fn(&self) -> NowFn {
            let c = self.clone();
            Arc::new(move || c.base + Duration::from_millis(c.millis.load(Ordering::SeqCst)))
        }
    }
}

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
