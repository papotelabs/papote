//! What the Unix spawns of this crate share beyond `process-wrap`: the lock that keeps a
//! terminal's descriptors out of other children, and the terminal itself ([`pty`]).

pub(crate) mod memory;
pub(crate) mod pty;
pub(crate) mod pty_front;

use std::sync::{Mutex, MutexGuard, TryLockError};

static SPAWN: Mutex<()> = Mutex::new(());

/// Held around every spawn of this crate, and around the moment `openpty` has made a terminal's
/// two descriptors and they are not yet close-on-exec: a child forked then would hold the
/// terminal open, and its output would never reach the end of file.
pub(crate) fn spawn_lock() -> MutexGuard<'static, ()> {
    SPAWN.lock().unwrap_or_else(|p| p.into_inner())
}

/// [`spawn_lock`] when no spawn holds it now, for [`crate::exit`].
pub(crate) fn try_spawn_lock() -> Option<MutexGuard<'static, ()>> {
    match SPAWN.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}
