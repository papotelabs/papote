//! A growing delay after repeated wrong master passwords, so a program that can call the store
//! cannot guess at the speed of Argon2id alone. The clock is injectable: tests move it instead
//! of sleeping.

use papote_core::secret_store::SecretStoreError;
use std::time::{Duration, Instant};

/// Wrong passwords allowed in a row before the delay starts.
const FREE_FAILURES: u32 = 5;

/// The longest a refusal lasts.
const MAX_DELAY: Duration = Duration::from_secs(5 * 60);

/// A source of time.
pub trait Clock: Send + Sync {
    /// Now, on a monotonic clock.
    fn now(&self) -> Instant;
}

/// The system's clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The failures so far and the end of the current refusal.
#[derive(Default)]
pub(crate) struct Throttle {
    failures: u32,
    blocked_until: Option<Instant>,
}

impl Throttle {
    /// `Ok` when a password may be tried at `now`; else an error saying when to come back.
    pub(crate) fn check(&self, now: Instant) -> Result<(), SecretStoreError> {
        match self.blocked_until {
            Some(until) if until > now => {
                let secs = (until - now).as_secs() + 1;
                Err(SecretStoreError::Io(format!(
                    "too many wrong master passwords: try again in {secs} s"
                )))
            }
            _ => Ok(()),
        }
    }

    /// Counts a wrong password at `now`: past [`FREE_FAILURES`], each doubles the delay.
    pub(crate) fn failed(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        if self.failures > FREE_FAILURES {
            let doublings = (self.failures - FREE_FAILURES - 1).min(16);
            let delay = Duration::from_secs(1u64 << doublings).min(MAX_DELAY);
            self.blocked_until = Some(now + delay);
        }
    }

    /// Forgets the failures: the right password was given.
    pub(crate) fn succeeded(&mut self) {
        *self = Self::default();
    }

    /// Counts the outcome of a password check: a wrong password fails, a success clears.
    pub(crate) fn record<T>(&mut self, now: Instant, result: &Result<T, SecretStoreError>) {
        match result {
            Ok(_) => self.succeeded(),
            Err(SecretStoreError::WrongPassword) => self.failed(now),
            Err(_) => {}
        }
    }
}
