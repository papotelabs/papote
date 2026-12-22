//! The time a response body may take: not one short limit for the whole request, which cut off
//! a big package on a slow line, but a limit on how long the body stalls ([`IDLE`]) and a
//! deadline for all of it sized to its length ([`Limits::for_length`]).

use futures_util::{Stream, StreamExt};
use std::time::Duration;
use tokio::time::Instant;
use tough::{TransportError, TransportErrorKind};

/// How long a body may send nothing before the request fails.
pub const IDLE: Duration = Duration::from_secs(15);
/// The time a body always gets, whatever its length (the answer's wait included by its caller).
pub const BASE: Duration = Duration::from_secs(15);
/// The allowance per MiB of body: a line of about 2 Mbit/s still finishes.
pub const PER_MIB: Duration = Duration::from_secs(4);
/// The longest the whole body may take, whatever its length (or when it is not told).
pub const MAX_TOTAL: Duration = Duration::from_secs(15 * 60);

/// The limits one body is read under.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The longest wait for the next chunk.
    pub idle: Duration,
    /// The longest the whole body may take, from when it starts.
    pub total: Duration,
}

impl Limits {
    /// [`IDLE`] and a deadline of [`BASE`] plus [`PER_MIB`] a MiB of `length` (the answer's
    /// `Content-Length`), at most [`MAX_TOTAL`]; the most when `length` is not told.
    pub fn for_length(length: Option<u64>) -> Self {
        let total = match length {
            Some(bytes) => {
                let mib = u32::try_from(bytes.div_ceil(1024 * 1024)).unwrap_or(u32::MAX);
                BASE.saturating_add(PER_MIB.saturating_mul(mib))
                    .min(MAX_TOTAL)
            }
            None => MAX_TOTAL,
        };
        Self { idle: IDLE, total }
    }
}

/// `stream`, ending with a timeout error (of `at`, the URL) when it stalls for more than
/// `limits.idle` or runs past `limits.total` from now; after the error it ends.
pub fn guarded<T, S>(
    stream: S,
    limits: Limits,
    at: String,
) -> impl Stream<Item = Result<T, TransportError>> + Send
where
    S: Stream<Item = Result<T, TransportError>> + Send + Unpin,
    T: Send,
{
    let deadline = Instant::now() + limits.total;
    futures_util::stream::unfold(Some((stream, at)), move |state| async move {
        let (mut stream, at) = state?;
        let wait = limits
            .idle
            .min(deadline.saturating_duration_since(Instant::now()));
        match tokio::time::timeout(wait, stream.next()).await {
            Ok(Some(item)) => Some((item, Some((stream, at)))),
            Ok(None) => None,
            Err(_) => {
                let cause = std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "the body stalled or ran past its deadline",
                );
                let error =
                    TransportError::new_with_cause(TransportErrorKind::Other, at.as_str(), cause);
                Some((Err(error), None))
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;

    const LIMITS: Limits = Limits {
        idle: Duration::from_secs(15),
        total: Duration::from_secs(60),
    };

    /// `count` chunks, each `every` after the one before, on tokio's virtual clock.
    fn slow(
        count: u32,
        every: Duration,
    ) -> impl Stream<Item = Result<u32, TransportError>> + Unpin {
        Box::pin(stream::unfold(0, move |n| async move {
            if n == count {
                return None;
            }
            tokio::time::sleep(every).await;
            Some((Ok(n), n + 1))
        }))
    }

    async fn drain(
        s: impl Stream<Item = Result<u32, TransportError>>,
    ) -> (usize, Option<TransportError>) {
        let mut s = Box::pin(s);
        let mut got = 0;
        while let Some(item) = s.next().await {
            match item {
                Ok(_) => got += 1,
                Err(e) => return (got, Some(e)),
            }
        }
        (got, None)
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_but_progressing_body_outlasting_the_old_limit_is_read_whole() {
        // 5 chunks, 10 s apart: 50 s in all, over the 15 s one limit used to cover it.
        let limits = Limits {
            total: Duration::from_secs(90),
            ..LIMITS
        };
        let started = Instant::now();
        let (got, error) = drain(guarded(
            slow(5, Duration::from_secs(10)),
            limits,
            "https://x/a".into(),
        ))
        .await;
        assert_eq!((got, error.is_none()), (5, true));
        assert!(started.elapsed() > Duration::from_secs(15));
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_stalls_past_the_idle_limit_fails() {
        let (got, error) = drain(guarded(
            slow(3, Duration::from_secs(16)),
            LIMITS,
            "https://x/a".into(),
        ))
        .await;
        assert_eq!(got, 0);
        assert!(error.is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_progresses_past_the_deadline_fails() {
        // 10 s apart is never idle, but the 6th chunk is due at 60 s, past the 55 s deadline.
        let limits = Limits {
            total: Duration::from_secs(55),
            ..LIMITS
        };
        let (got, error) = drain(guarded(
            slow(20, Duration::from_secs(10)),
            limits,
            "https://x/a".into(),
        ))
        .await;
        assert_eq!(got, 5, "the chunk due after the deadline is never read");
        assert!(error.is_some());
    }

    #[test]
    fn the_deadline_grows_with_the_length_up_to_a_cap() {
        let total = |l| Limits::for_length(l).total;
        assert_eq!(total(Some(0)), BASE);
        assert_eq!(total(Some(1)), BASE + PER_MIB);
        assert_eq!(total(Some(10 * 1024 * 1024)), BASE + PER_MIB * 10);
        assert_eq!(total(Some(u64::MAX)), MAX_TOTAL);
        assert_eq!(total(None), MAX_TOTAL);
        assert_eq!(Limits::for_length(None).idle, IDLE);
    }
}
