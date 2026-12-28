//! The seats of connections that have not passed their handshake: at most so many in all, and at
//! most so many from one address (an IPv6 address counts by its /56, see [`seat_key`]). A seat is
//! given back when it is dropped, whatever ended the connection.
//!
//! When every seat is taken, a newcomer is not turned away while some connection has not yet sent
//! a complete request (its head, then the body of a sign-in: [`Seat::body_awaited`]): the oldest
//! such one is closed and its seat goes to the newcomer ([`Seats::take_or_evict`]). Idle sockets
//! cannot then shut out a client that speaks.
//!
//! The front door keeps a second pool of the same kind for the long static answers being written
//! ([`crate::front::Limits::downloads`]): taken with [`Seats::take`], which never closes anyone.

use crate::rate_limit::key_of;
use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};

/// How long a newcomer waits for the seat of a connection it has told to leave.
const EVICTION_WAIT: Duration = Duration::from_secs(1);

/// Why a seat was not given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Full {
    /// Every seat of the server is taken.
    Everywhere,
    /// The address holds as many as it may.
    ThisAddress,
}

/// The key an address is counted under for seats: like [`key_of`], but an IPv6 address by its
/// /56 (a subscriber is given a /56 or a /48 and can open sockets from any /64 of it). The rate
/// limiter keeps counting by /64.
pub fn seat_key(ip: IpAddr) -> IpAddr {
    match key_of(ip) {
        IpAddr::V6(v6) => {
            let mut o = v6.octets();
            o[7..].fill(0);
            IpAddr::V6(o.into())
        }
        v4 => v4,
    }
}

#[derive(Default)]
struct State {
    book: HashMap<IpAddr, usize>,
    /// The seats whose connection has not sent a whole request (its head, or the body of a
    /// sign-in after it), oldest first.
    young: BTreeMap<u64, Arc<Notify>>,
    next: u64,
}

type Shared = Arc<Mutex<State>>;

fn lock(state: &Shared) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The seats.
#[derive(Clone)]
pub struct Seats {
    all: Arc<Semaphore>,
    state: Shared,
    per_ip: usize,
}

/// One seat. Held until the WebSocket handshake has passed or the answer is written.
pub struct Seat {
    _permit: OwnedSemaphorePermit,
    state: Shared,
    per_ip: usize,
    /// The address it is counted under; `None`: a trusted proxy's, not counted per address.
    key: Option<IpAddr>,
    id: u64,
    /// Told when the seat is wanted by a newcomer.
    leave: Arc<Notify>,
}

impl Seats {
    /// `all` seats, at most `per_ip` of them for one address.
    pub fn new(all: usize, per_ip: usize) -> Self {
        Self {
            all: Arc::new(Semaphore::new(all)),
            state: Shared::default(),
            per_ip,
        }
    }

    /// A seat for a connection from `peer`. `exempt`: `peer` is a trusted proxy, which stands for
    /// many clients and is not counted per address (the client behind it is, once its address is
    /// known: [`Seat::move_to`]). Never closes another connection: see
    /// [`Seats::take_or_evict`].
    pub fn take(&self, peer: IpAddr, exempt: bool) -> Result<Seat, Full> {
        let permit = self
            .all
            .clone()
            .try_acquire_owned()
            .map_err(|_| Full::Everywhere)?;
        self.seat(permit, peer, exempt)
    }

    /// Like [`Seats::take`], but when every seat is taken the oldest connection that has not yet
    /// sent a whole request ([`Seat::head_in`], [`Seat::body_awaited`]) is told to leave and the
    /// newcomer takes its seat. `Full::Everywhere` only when there is no such connection (or it does not leave in
    /// time). An address at its own cap is refused without closing anyone.
    pub async fn take_or_evict(&self, peer: IpAddr, exempt: bool) -> Result<Seat, Full> {
        match self.take(peer, exempt) {
            Err(Full::Everywhere) => {}
            other => return other,
        }
        if !exempt && self.address_full(seat_key(peer)) {
            return Err(Full::ThisAddress);
        }
        if !self.evict_oldest() {
            return Err(Full::Everywhere);
        }
        let wait = self.all.clone().acquire_owned();
        let permit = match tokio::time::timeout(EVICTION_WAIT, wait).await {
            Ok(Ok(permit)) => permit,
            _ => return Err(Full::Everywhere),
        };
        self.seat(permit, peer, exempt)
    }

    fn seat(&self, permit: OwnedSemaphorePermit, peer: IpAddr, exempt: bool) -> Result<Seat, Full> {
        let key = (!exempt).then(|| seat_key(peer));
        let mut state = lock(&self.state);
        if let Some(key) = key {
            let held = state.book.entry(key).or_insert(0);
            if *held >= self.per_ip {
                return Err(Full::ThisAddress);
            }
            *held += 1;
        }
        let id = state.next;
        state.next += 1;
        let leave = Arc::new(Notify::new());
        state.young.insert(id, leave.clone());
        Ok(Seat {
            _permit: permit,
            state: self.state.clone(),
            per_ip: self.per_ip,
            key,
            id,
            leave,
        })
    }

    fn address_full(&self, key: IpAddr) -> bool {
        lock(&self.state)
            .book
            .get(&key)
            .is_some_and(|held| *held >= self.per_ip)
    }

    /// Tells the oldest connection without a whole head to leave. Whether there was one.
    fn evict_oldest(&self) -> bool {
        let oldest = lock(&self.state).young.pop_first();
        match oldest {
            Some((_, leave)) => {
                leave.notify_one();
                true
            }
            None => false,
        }
    }

    /// How many addresses hold a seat now.
    pub fn addresses(&self) -> usize {
        lock(&self.state).book.len()
    }
}

impl Seat {
    /// Counts the seat under `client` (the address behind a trusted proxy) instead of where it
    /// was. `false` when `client` already holds as many as it may: the seat stays where it was.
    pub fn move_to(&mut self, client: IpAddr) -> bool {
        let to = seat_key(client);
        if self.key == Some(to) {
            return true;
        }
        let mut state = lock(&self.state);
        let held = state.book.entry(to).or_insert(0);
        if *held >= self.per_ip {
            if *held == 0 {
                state.book.remove(&to);
            }
            return false;
        }
        *held += 1;
        release(&mut state.book, self.key.replace(to));
        true
    }

    /// The connection has sent a whole request head: it is no longer the one to close when the
    /// seats run out.
    pub fn head_in(&self) {
        lock(&self.state).young.remove(&self.id);
    }

    /// The connection waits on its peer again (the body of a sign-in, after its head): until
    /// [`Seat::head_in`] is called again it may be closed for a newcomer, as before its head, in
    /// the place its age gives it. The caller waits on [`Seat::evicted`] beside the read.
    pub fn body_awaited(&self) {
        lock(&self.state).young.insert(self.id, self.leave.clone());
    }

    /// Completes when a newcomer needs this seat and it is among the oldest without a whole
    /// request: the connection is to close at once. Never completes after [`Seat::head_in`],
    /// unless the seat was told to leave just before it.
    pub async fn evicted(&self) {
        self.leave.notified().await;
    }
}

fn release(book: &mut HashMap<IpAddr, usize>, key: Option<IpAddr>) {
    let Some(key) = key else { return };
    if let Some(held) = book.get_mut(&key) {
        *held = held.saturating_sub(1);
        if *held == 0 {
            book.remove(&key);
        }
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut state = lock(&self.state);
        state.young.remove(&self.id);
        release(&mut state.book, self.key);
    }
}

#[cfg(test)]
#[path = "seats_tests.rs"]
mod tests;
