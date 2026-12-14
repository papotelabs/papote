//! A nested run is driven **beside** its caller, never inside its caller's poll.
//!
//! A `papote.call_agent` nested run used to be awaited inside the call that asked for it: the
//! called agent's whole loop was polled from the bottom of its caller's, so each level of a
//! call tree put its loop's frames on the thread's stack on top of its callers'. An unoptimised
//! build spends about 0.9 MB a level on an outside agent's loop: one nested call came close to
//! a 2 MiB worker thread's stack and a second overflowed it, which ends the whole server.
//!
//! Here the caller hands the run over ([`drive_beside`]) and waits for it, and the turn's
//! driver ([`Engine::drive_with_nested`]) polls it from the top, as it polls the turn's own
//! loop. The stack holds one loop at a time, whatever the depth of the tree.
//!
//! One task, plain std: the driver polls the turn's loop and every nested run with the task's
//! own waker, and polls them all again in the same wake while one of them moved, so a caller
//! waiting for a run that just ended needs no waker of its own.

use super::drive::{Driven, Run};
use super::signal::Flag;
use super::{Engine, EngineError};
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;

/// How a nested run's drive ended: the run as its loop left it, or the loop's failure.
type Ended = Result<Box<Run>, EngineError>;

/// A nested run being driven; it borrows the engine only.
type NestedDrive<'e> = Pin<Box<dyn Future<Output = Ended> + Send + 'e>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // What the lock guards stays valid even if a holder panicked.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Where the runs of one turn's call tree hand their nested runs to the turn's driver. One per
/// drive, shared by the turn's [`Run`] and every nested one ([`Run::nested`]).
#[derive(Default)]
pub(in crate::engine) struct NestDesk {
    /// Handed over and not yet taken by the driver.
    asked: Mutex<Vec<Asked>>,
}

/// A nested run to drive, and where its caller waits for it.
struct Asked {
    run: Box<Run>,
    reply: Arc<Reply>,
}

/// Where a caller waits for its nested run.
#[derive(Default)]
struct Reply(Mutex<ReplyState>);

#[derive(Default)]
enum ReplyState {
    /// The run is being driven.
    #[default]
    Driving,
    /// The run ended; the caller has not read it yet.
    Ended(Ended),
    /// The caller is gone, or has read the end: nothing more is driven for it.
    Left,
}

/// A caller's wait: dropped before the end (the caller's future was dropped), the run is
/// dropped by the driver too, as it was when the caller held it.
struct Waiting(Arc<Reply>);

impl Drop for Waiting {
    fn drop(&mut self) {
        *lock(&self.0.0) = ReplyState::Left;
    }
}

impl Waiting {
    fn poll_ended(&self) -> Poll<Ended> {
        let mut state = lock(&self.0.0);
        match std::mem::replace(&mut *state, ReplyState::Left) {
            ReplyState::Ended(ended) => Poll::Ready(ended),
            // Polled again by the driver in the wake the run ends in (the module's doc).
            ReplyState::Driving => {
                *state = ReplyState::Driving;
                Poll::Pending
            }
            // Never reached: a future is not polled after it answered.
            ReplyState::Left => Poll::Pending,
        }
    }
}

/// Empties the desk when the driver lets go: a run still on it holds the desk itself.
struct Emptied<'d>(&'d NestDesk);

impl Drop for Emptied<'_> {
    fn drop(&mut self) {
        let left = std::mem::take(&mut *lock(&self.0.asked));
        drop(left);
    }
}

/// Has the driver of `nested`'s turn drive it to where its loop lets go (it ended, waits on a
/// card or was stopped: its turn's status says which), and returns it. Stop is the turn's own
/// flag, which the nested run shares ([`Run::nested`]).
///
/// # Errors
/// The failure of the nested run's loop; the run is dropped then.
pub(super) async fn drive_beside(nested: Run) -> Result<Box<Run>, EngineError> {
    let desk = nested.beside.clone();
    let waiting = Waiting(Arc::default());
    lock(&desk.asked).push(Asked {
        run: Box::new(nested),
        reply: waiting.0.clone(),
    });
    poll_fn(|_| waiting.poll_ended()).await
}

impl Engine {
    /// [`Engine::drive_run`] of a turn's own run, with every nested run its call tree hands
    /// over ([`drive_beside`]) driven beside it: each is polled from here, so the stack never
    /// holds a caller's loop under the loop of the agent it called.
    pub(super) async fn drive_with_nested(
        &self,
        run: &mut Run,
        stop: &Flag,
    ) -> Result<Driven, EngineError> {
        let desk = run.beside.clone();
        let _emptied = Emptied(&desk);
        let mut main = Box::pin(self.drive_run(run, stop));
        let mut nested: Vec<(Arc<Reply>, NestedDrive<'_>)> = Vec::new();
        poll_fn(|cx| {
            loop {
                if let Poll::Ready(driven) = main.as_mut().poll(cx) {
                    return Poll::Ready(driven);
                }
                let asked = std::mem::take(&mut *lock(&desk.asked));
                // Whether anyone may go on where it returned `Pending`: polled again if so.
                let mut moved = !asked.is_empty();
                nested.extend(
                    asked
                        .into_iter()
                        .map(|a| (a.reply, self.nested_drive(a.run))),
                );
                nested.retain_mut(|(reply, drive)| {
                    if matches!(*lock(&reply.0), ReplyState::Left) {
                        return false;
                    }
                    let Poll::Ready(ended) = drive.as_mut().poll(cx) else {
                        return true;
                    };
                    *lock(&reply.0) = ReplyState::Ended(ended);
                    moved = true;
                    false
                });
                // A nested run called an agent itself.
                moved |= !lock(&desk.asked).is_empty();
                if !moved {
                    return Poll::Pending;
                }
            }
        })
        .await
    }

    /// The drive of a nested run handed over: its loop, then the run as the loop left it.
    fn nested_drive(&self, mut run: Box<Run>) -> NestedDrive<'_> {
        Box::pin(async move {
            let signals = run.signals.clone();
            self.drive_run(&mut run, &signals.stop).await?;
            Ok(run)
        })
    }
}
