//! Bounds a check of the feed: it ends within [`CHECK_TIMEOUT`], and a panic inside it ends it
//! too, as an error. Without this, a feed that never answers (or a bug in the updater) would
//! leave the update state in `checking` forever, and every later check would be skipped.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

/// How long a check of the feed may take, from asking to the answer read.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

/// What a check says when it took longer than its limit.
pub const TIMED_OUT: &str =
    "Checking for a Papote update took too long and was stopped. Check again later.";

/// What a check says when it panicked.
pub const PANICKED: &str = "Checking for a Papote update failed unexpectedly. Check again later.";

/// A future whose panic, while polled, becomes `Err(())`. The inner future is dropped after a
/// panic and never polled again; it shares no lock with the caller (the update lock is not
/// held during a check), so nothing is left half-changed.
struct CatchPanic<F>(Pin<Box<F>>);

impl<F: Future> Future for CatchPanic<F> {
    type Output = Result<F::Output, ()>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let inner = self.get_mut().0.as_mut();
        match catch_unwind(AssertUnwindSafe(|| inner.poll(cx))) {
            Ok(Poll::Ready(v)) => Poll::Ready(Ok(v)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(Err(())),
        }
    }
}

/// Runs `check` for at most `limit`; a timeout or a panic becomes an error sentence.
pub async fn bounded<T, F>(limit: Duration, check: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>>,
{
    match tokio::time::timeout(limit, CatchPanic(Box::pin(check))).await {
        Ok(Ok(result)) => result,
        Ok(Err(())) => Err(PANICKED.into()),
        Err(_) => Err(TIMED_OUT.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_check_that_never_ends_times_out() {
        let r: Result<(), String> = bounded(CHECK_TIMEOUT, std::future::pending()).await;
        assert_eq!(r, Err(TIMED_OUT.into()));
    }

    #[tokio::test]
    async fn a_panic_becomes_an_error() {
        let r: Result<(), String> =
            bounded(CHECK_TIMEOUT, async { panic!("in the updater") }).await;
        assert_eq!(r, Err(PANICKED.into()));
    }

    #[tokio::test]
    async fn an_answer_in_time_passes_through() {
        assert_eq!(bounded(CHECK_TIMEOUT, async { Ok(7) }).await, Ok(7));
        let e: Result<(), String> = bounded(CHECK_TIMEOUT, async { Err("x".into()) }).await;
        assert_eq!(e, Err("x".into()));
    }
}
