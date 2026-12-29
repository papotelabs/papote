//! What the server knows of the browsers on its connections, in memory only:
//!
//! - **In front.** A device with Papote in front is not pushed to: it shows the entry itself.
//!   `push.front` holds it per connection, as a lease the shell renews about every 30 s, since a
//!   phone can freeze with its socket half open: it lapses after [`FRONT_LEASE`], and ends with
//!   `front: false` or the connection's close. Only that subscription is held back.
//! - **Session ties.** The subscriptions a session saved with `push.subscribe`, so its sign-out
//!   removes them, whether the shell unsubscribed first or not. A tie that ended refuses new ids:
//!   a subscribe still saving when its session signs out removes its own row ([`Tie::add`]).
//!   Never a session's value: its number in this process.
//!
//! An id the browser only names (`push.updatePrefs`, `push.front`) is tied to its session only
//! when no other live session holds it ([`Devices::claim`]): a connection that learnt another
//! device's id cannot make its own sign-out remove it. That is how ids find a session again
//! after a restart, when sessions (memory only) are all new and every id is tied to none: the
//! shell calls `push.updatePrefs` with its kept id at each connection ready (`check` in
//! `shell/src/state/push.ts`), or subscribes anew.
//!
//! Ties follow the sessions' liveness ([`Devices::watch_sessions`]): a session that expired or
//! was evicted loses its tie at the next bind or claim (what it saved outlives it, as an expiry
//! is no sign-out), and a connection whose session signed out during its handshake gets an
//! ended tie, so it ties nothing.

use crate::hub::ConnId;
use crate::sessions::SessionSerial;
use papote_core::ids::PushSubscriptionId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;
use tokio::time::Instant;

/// How long a `push.front` holds without being repeated.
pub const FRONT_LEASE: Duration = Duration::from_secs(75);

/// Whether the session numbered so is live: [`crate::sessions::Sessions::is_serial_live`]. It
/// may take the sessions' lock, under the devices' own (the sessions never call back into the
/// devices while they hold theirs).
pub type Liveness = Arc<dyn Fn(SessionSerial) -> bool + Send + Sync>;

/// The subscriptions one session is tied to.
#[derive(Debug, Default)]
pub struct Tie {
    state: Mutex<TieState>,
}

#[derive(Debug, Default)]
struct TieState {
    ended: bool,
    ids: BTreeSet<PushSubscriptionId>,
}

impl Tie {
    fn lock(&self) -> std::sync::MutexGuard<'_, TieState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One already ended: its session signed out before its connection was bound.
    fn ended_already() -> Self {
        let tie = Self::default();
        tie.lock().ended = true;
        tie
    }

    /// Ties `id` to the session; `false` when its session signed out (the caller removes it).
    pub fn add(&self, id: &PushSubscriptionId) -> bool {
        let mut s = self.lock();
        if !s.ended {
            s.ids.insert(id.clone());
        }
        !s.ended
    }

    /// Whether its session signed out.
    pub fn ended(&self) -> bool {
        self.lock().ended
    }

    fn holds(&self, id: &PushSubscriptionId) -> bool {
        self.lock().ids.contains(id)
    }

    /// Ends it: what it held, for removal.
    fn end(&self) -> Vec<PushSubscriptionId> {
        let mut s = self.lock();
        s.ended = true;
        std::mem::take(&mut s.ids).into_iter().collect()
    }
}

#[derive(Default)]
struct Conn {
    tie: Option<Arc<Tie>>,
    front: Option<(PushSubscriptionId, Instant)>,
}

#[derive(Default)]
struct State {
    conns: HashMap<ConnId, Conn>,
    ties: BTreeMap<SessionSerial, Arc<Tie>>,
}

/// The connections' browsers.
#[derive(Default)]
pub struct Devices {
    state: Mutex<State>,
    live: OnceLock<Liveness>,
}

impl Devices {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ties follow `live` from now on (once; before it, every session counts as live).
    pub fn watch_sessions(&self, live: Liveness) {
        let _ = self.live.set(live);
    }

    fn is_live(&self, serial: SessionSerial) -> bool {
        self.live.get().is_none_or(|live| live(serial))
    }

    /// Drops the ties of sessions no longer live (expired or evicted; a sign-out removed its own).
    fn prune(&self, s: &mut State) {
        s.ties.retain(|serial, _| self.is_live(*serial));
    }

    /// A connection opened with the session `session` (`None`: with the access key). A session
    /// that signed out since its handshake began is bound to an ended tie.
    pub fn bind(&self, conn: ConnId, session: Option<SessionSerial>) {
        let mut s = self.state();
        self.prune(&mut s);
        // Checked under the devices' lock: a sign-out after it finds the tie and ends it.
        let tie = session.map(|serial| {
            if self.is_live(serial) {
                s.ties.entry(serial).or_default().clone()
            } else {
                Arc::new(Tie::ended_already())
            }
        });
        s.conns.insert(conn, Conn { tie, front: None });
    }

    /// The connection closed: its lease ends.
    pub fn release(&self, conn: ConnId) {
        self.state().conns.remove(&conn);
    }

    /// The tie of the connection's session, if it has one.
    pub fn tie_of(&self, conn: ConnId) -> Option<Arc<Tie>> {
        self.state().conns.get(&conn).and_then(|c| c.tie.clone())
    }

    /// The connection named `id` without having made it: ties it to the connection's session
    /// unless another live session holds it. Whether it is tied to this session now.
    pub fn claim(&self, conn: ConnId, id: &PushSubscriptionId) -> bool {
        let mut s = self.state();
        let Some(tie) = s.conns.get(&conn).and_then(|c| c.tie.clone()) else {
            return false;
        };
        self.prune(&mut s);
        let elsewhere = s
            .ties
            .values()
            .any(|t| !Arc::ptr_eq(t, &tie) && t.holds(id));
        !elsewhere && tie.add(id)
    }

    /// `push.front` of the connection: `id`'s device is in front until the lease lapses, or no
    /// longer.
    pub fn set_front(&self, conn: ConnId, id: &PushSubscriptionId, front: bool, now: Instant) {
        let mut s = self.state();
        let lease = front.then(|| (id.clone(), now + FRONT_LEASE));
        // A connection bound by no front door (none should be) still has its lease.
        s.conns.entry(conn).or_default().front = lease;
    }

    /// Whether `id`'s device has Papote in front at `now`, on any of its connections.
    pub fn is_front(&self, id: &PushSubscriptionId, now: Instant) -> bool {
        self.state().conns.values().any(|c| {
            c.front
                .as_ref()
                .is_some_and(|(f, until)| f == id && now < *until)
        })
    }

    /// The session `serial` signed out: the ids it was tied to, to remove.
    pub fn sign_out(&self, serial: SessionSerial) -> Vec<PushSubscriptionId> {
        let tie = self.state().ties.remove(&serial);
        tie.map(|t| t.end()).unwrap_or_default()
    }

    /// Every session signed out: every tie ends (the caller removes every subscription).
    pub fn sign_out_all(&self) {
        let ties = std::mem::take(&mut self.state().ties);
        for tie in ties.values() {
            tie.end();
        }
    }
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
