//! Work that runs in a task of its own, not tied to the request that asked for it: callers
//! join it and wait for it only as long as they can afford, and its result is kept by its end
//! callback even when nobody waits any more. `claude.status` reads `/usage` and runs a refresh's
//! Detect this way ([`crate::claude_status`]), so a slow reading arrives late rather than being
//! lost with a request the plugin host ended.

use std::future::Future;
use tokio::sync::watch;
use tokio::time::Instant;

/// A handle on a started task: ends when the task did, however it ended (done, panicked, or
/// dropped with the runtime). Cheap to clone; any number of callers wait on it.
#[derive(Clone)]
pub(crate) struct Running(watch::Receiver<()>);

impl Running {
    /// Waits for the task's end until `deadline`; whether it ended by then.
    pub(crate) async fn ended_by(mut self, deadline: Instant) -> bool {
        // Nothing is ever sent: `changed` fails once the task drops the sender, at its end.
        let end = async move { while self.0.changed().await.is_ok() {} };
        tokio::time::timeout_at(deadline, end).await.is_ok()
    }
}

/// Spawns `work`, then hands its output to `end`: `Some` when it finished, `None` when it
/// panicked or was dropped unfinished. `end` always runs, exactly once, before the task's
/// [`Running`] ends, so whatever `end` records is in place when a waiter wakes. It runs where
/// the task ends (a panic's unwinding included): it must not block nor panic.
pub(crate) fn spawn<T, W, E>(work: W, end: E) -> Running
where
    T: Send + 'static,
    W: Future<Output = T> + Send + 'static,
    E: FnOnce(Option<T>) + Send + 'static,
{
    let (done, running) = watch::channel(());
    let mut ending = Ending {
        end: Some(end),
        out: None,
        _done: done,
    };
    tokio::spawn(async move {
        ending.out = Some(work.await);
        // `ending` drops here, or during a panic's unwinding, or with the unpolled task.
    });
    Running(running)
}

/// Calls `end` when dropped, then drops the sender: the order a waiter relies on.
struct Ending<T, E: FnOnce(Option<T>)> {
    end: Option<E>,
    out: Option<T>,
    /// Dropped after [`Drop::drop`] has run `end`: fields drop once the body is done.
    _done: watch::Sender<()>,
}

impl<T, E: FnOnce(Option<T>)> Drop for Ending<T, E> {
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            end(self.out.take());
        }
    }
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::sync::Semaphore;

    #[tokio::test(start_paused = true)]
    async fn a_waiter_stops_at_its_deadline_and_the_end_still_comes() {
        let gate = Arc::new(Semaphore::new(0));
        let got = Arc::new(Mutex::new(None));
        let (g, kept) = (gate.clone(), got.clone());
        let running = spawn(
            async move {
                let _ = g.acquire().await;
                7
            },
            move |out| *kept.lock().unwrap() = Some(out),
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        assert!(!running.clone().ended_by(deadline).await);
        assert_eq!(Instant::now(), deadline, "it waited exactly its budget");
        assert_eq!(*got.lock().unwrap(), None);
        gate.add_permits(1);
        let later = Instant::now() + Duration::from_secs(3);
        assert!(running.ended_by(later).await);
        assert_eq!(*got.lock().unwrap(), Some(Some(7)));
    }

    #[tokio::test]
    async fn a_panicked_task_still_ends_with_none() {
        let got = Arc::new(Mutex::new(None));
        let kept = got.clone();
        let running = spawn(async { panic!("the work broke") }, move |out: Option<()>| {
            *kept.lock().unwrap() = Some(out)
        });
        let deadline = Instant::now() + Duration::from_secs(60);
        assert!(running.ended_by(deadline).await);
        assert_eq!(*got.lock().unwrap(), Some(None));
    }
}
