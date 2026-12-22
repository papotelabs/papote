//! Browser sessions: what `POST /papote/session` gives in exchange for the access key, and the
//! WebSocket takes as `token.<session>`. Memory only (a restart signs the browser out), 64
//! lowercase hex characters from the system's CSPRNG, a fixed life of 12 hours, at most 16 live
//! (the oldest is dropped for a new one). A session value is never in a log, a `Debug` or an error.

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

struct Entry {
    value: String,
    created: Instant,
    /// Dropped with the entry (signed out, evicted or swept), which the watches see.
    gone: watch::Sender<()>,
}

/// What a WebSocket opened with a session holds: it ends when the session is signed out or
/// dropped, or when its life is over.
#[derive(Debug)]
pub struct SessionWatch {
    gone: watch::Receiver<()>,
    left: Duration,
}

impl SessionWatch {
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
        live.retain(|e| now.saturating_duration_since(e.created) < SESSION_LIFE);
        while live.len() >= MAX_SESSIONS {
            live.remove(0);
        }
        live.push(Entry {
            value: value.clone(),
            created: now,
            gone: watch::channel(()).0,
        });
        Some(value)
    }

    /// Whether `candidate` is a live session. Every live one is compared, none stops the loop.
    pub fn is_live(&self, candidate: &str) -> bool {
        let now = (self.now)();
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.iter().fold(false, |found, e| {
            let fresh = now.saturating_duration_since(e.created) < SESSION_LIFE;
            (constant_time_eq(&e.value, candidate) & fresh) | found
        })
    }

    /// How long `candidate` has still to live; `None` when it is not a live session. Every live
    /// one is compared, none stops the loop.
    pub fn time_left(&self, candidate: &str) -> Option<Duration> {
        let now = (self.now)();
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let mut left = None;
        for e in live.iter() {
            let age = now.saturating_duration_since(e.created);
            if constant_time_eq(&e.value, candidate) & (age < SESSION_LIFE) {
                left = Some(SESSION_LIFE - age);
            }
        }
        left
    }

    /// A watch on the live session `candidate`, to close what was opened with it; `None` when it
    /// is not live.
    pub fn watch(&self, candidate: &str) -> Option<SessionWatch> {
        let now = (self.now)();
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found = None;
        for e in live.iter() {
            let age = now.saturating_duration_since(e.created);
            if constant_time_eq(&e.value, candidate) & (age < SESSION_LIFE) {
                found = Some(SessionWatch {
                    gone: e.gone.subscribe(),
                    left: SESSION_LIFE - age,
                });
            }
        }
        found
    }

    /// Ends the session `candidate`; whether it was live.
    pub fn end(&self, candidate: &str) -> bool {
        let now = (self.now)();
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let before = live.len();
        let mut was_live = false;
        live.retain(|e| {
            let same = constant_time_eq(&e.value, candidate);
            was_live |= same && now.saturating_duration_since(e.created) < SESSION_LIFE;
            !same
        });
        was_live && live.len() < before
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
