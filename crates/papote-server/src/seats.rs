//! The seats of connections that have not passed their handshake: at most so many in all, and at
//! most so many from one address (counted as the rate limiter counts it: an IPv6 /64 is one
//! address). A seat is given back when it is dropped, whatever ended the connection.

use crate::rate_limit::key_of;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

type Book = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// Why a seat was not given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Full {
    /// Every seat of the server is taken.
    Everywhere,
    /// The address holds as many as it may.
    ThisAddress,
}

/// The seats.
#[derive(Clone)]
pub struct Seats {
    all: Arc<Semaphore>,
    book: Book,
    per_ip: usize,
}

/// One seat. Held until the WebSocket handshake has passed or the answer is written.
pub struct Seat {
    _permit: OwnedSemaphorePermit,
    book: Book,
    per_ip: usize,
    /// The address it is counted under; `None`: a trusted proxy's, not counted per address.
    key: Option<IpAddr>,
}

impl Seats {
    /// `all` seats, at most `per_ip` of them for one address.
    pub fn new(all: usize, per_ip: usize) -> Self {
        Self {
            all: Arc::new(Semaphore::new(all)),
            book: Book::default(),
            per_ip,
        }
    }

    /// A seat for a connection from `peer`. `exempt`: `peer` is a trusted proxy, which stands for
    /// many clients and is not counted per address (the client behind it is, once its address is
    /// known: [`Seat::move_to`]).
    pub fn take(&self, peer: IpAddr, exempt: bool) -> Result<Seat, Full> {
        let permit = self
            .all
            .clone()
            .try_acquire_owned()
            .map_err(|_| Full::Everywhere)?;
        let key = (!exempt).then(|| key_of(peer));
        if let Some(key) = key {
            let mut book = self.book.lock().unwrap_or_else(PoisonError::into_inner);
            let held = book.entry(key).or_insert(0);
            if *held >= self.per_ip {
                return Err(Full::ThisAddress);
            }
            *held += 1;
        }
        Ok(Seat {
            _permit: permit,
            book: self.book.clone(),
            per_ip: self.per_ip,
            key,
        })
    }

    /// How many addresses hold a seat now.
    pub fn addresses(&self) -> usize {
        self.book
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

impl Seat {
    /// Counts the seat under `client` (the address behind a trusted proxy) instead of where it
    /// was. `false` when `client` already holds as many as it may: the seat stays where it was.
    pub fn move_to(&mut self, client: IpAddr) -> bool {
        let to = key_of(client);
        if self.key == Some(to) {
            return true;
        }
        let mut book = self.book.lock().unwrap_or_else(PoisonError::into_inner);
        let held = book.entry(to).or_insert(0);
        if *held >= self.per_ip {
            if *held == 0 {
                book.remove(&to);
            }
            return false;
        }
        *held += 1;
        release(&mut book, self.key.replace(to));
        true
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
        let mut book = self.book.lock().unwrap_or_else(PoisonError::into_inner);
        release(&mut book, self.key);
    }
}

#[cfg(test)]
#[path = "seats_tests.rs"]
mod tests;
