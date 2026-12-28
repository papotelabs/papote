//! Ending this process without leaving a child half started.

use std::sync::MutexGuard;
use std::time::{Duration, Instant};

#[cfg(unix)]
use crate::unix::try_spawn_lock;
#[cfg(windows)]
use crate::windows::try_spawn_lock;

/// How long [`exit`] waits for a spawn under way before it exits anyway.
const SPAWN_WAIT: Duration = Duration::from_secs(5);

/// How often [`exit`] looks whether the spawn under way is done.
const POLL: Duration = Duration::from_millis(5);

/// Ends this process with `code`, once no spawn of this crate is under way.
///
/// Call it rather than `std::process::exit` in a binary whose tasks may still start processes.
/// On Windows a child starts suspended, then is moved into its kill-on-close Job object and
/// resumed. An exit between the two left it suspended for ever, in no Job this process held,
/// with the handles it inherited open: whoever waited for this process's pipes to close, or for
/// its Job object to empty (`papote-server`'s parent does both), waited for ever. Holding the
/// spawn lock first, every child is either in its Job object, and dies with this process, or
/// not started. Past [`SPAWN_WAIT`] (a spawn stuck in the OS) it exits anyway, saying so.
pub fn exit(code: i32) -> ! {
    let held = hold_spawns(SPAWN_WAIT);
    if held.is_none() {
        eprintln!(
            "papote-process: a process was still being started after {} s; exiting anyway",
            SPAWN_WAIT.as_secs()
        );
    }
    std::process::exit(code)
}

/// The spawn lock, taken within `within`; `None` when a spawn held it all that time.
fn hold_spawns(within: Duration) -> Option<MutexGuard<'static, ()>> {
    let deadline = Instant::now() + within;
    loop {
        if let Some(held) = try_spawn_lock() {
            return Some(held);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn the_exit_waits_for_a_spawn_under_way_and_gives_up_past_its_bound() {
        let (held_tx, held_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let spawning = std::thread::spawn(move || {
            #[cfg(unix)]
            let lock = crate::unix::spawn_lock();
            #[cfg(windows)]
            let lock = crate::windows::spawn_lock();
            held_tx.send(()).unwrap();
            let _ = release_rx.recv();
            drop(lock);
        });
        held_rx.recv().unwrap();
        // Held by the "spawn" all along: the bound passes.
        assert!(hold_spawns(Duration::from_millis(20)).is_none());
        // Released: taken, however long the bound.
        release_tx.send(()).unwrap();
        assert!(hold_spawns(Duration::from_secs(60)).is_some());
        spawning.join().unwrap();
    }
}
