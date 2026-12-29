//! Moving bytes through the proxy: each side wrapped in a [`Metered`] stream that counts what is
//! written to it, so a connection that ends in an error still reports the bytes it moved, and
//! an idle limit, so a connection on which nothing moves for [`IDLE`] is closed instead of
//! holding its sockets forever.

use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// How long a connection may move nothing before the proxy closes it. Generous: a client that
/// keeps a pooled connection or a quiet stream open is the common case, a stuck peer the rare
/// one; either way the client can open a new connection.
pub(crate) const IDLE: Duration = Duration::from_secs(10 * 60);

/// The bytes one connection moved, and when it last moved any.
pub(crate) struct Meter {
    start: Instant,
    bytes: AtomicU64,
    /// Milliseconds from `start` to the last write.
    last: AtomicU64,
}

impl Meter {
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
            bytes: AtomicU64::new(0),
            last: AtomicU64::new(0),
        }
    }

    /// The bytes written so far, to either side.
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    fn moved(&self, n: usize) {
        self.bytes.fetch_add(n as u64, Ordering::Relaxed);
        let now = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.last.store(now, Ordering::Relaxed);
    }

    /// Resolves once nothing has moved for `idle`.
    pub(crate) async fn idle_for(&self, idle: Duration) {
        loop {
            let last = self.start + Duration::from_millis(self.last.load(Ordering::Relaxed));
            let deadline = last + idle;
            if Instant::now() >= deadline {
                return;
            }
            tokio::time::sleep_until(deadline.into()).await;
        }
    }

    /// Why a connection was closed for being idle.
    pub(crate) fn idle_reason(idle: Duration) -> String {
        format!("closed after {} s without traffic", idle.as_secs())
    }
}

/// A stream whose writes are counted on a [`Meter`]: every byte the proxy moves is written to
/// one side or the other, once.
pub(crate) struct Metered<'a, S> {
    inner: &'a mut S,
    meter: &'a Meter,
}

impl<'a, S> Metered<'a, S> {
    pub(crate) fn new(inner: &'a mut S, meter: &'a Meter) -> Self {
        Self { inner, meter }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Metered<'_, S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut *self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Metered<'_, S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let polled = Pin::new(&mut *self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = &polled {
            self.meter.moved(*n);
        }
        polled
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut *self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut *self.inner).poll_shutdown(cx)
    }
}

/// Copies both ways until both sides closed, either failed, nothing moved for `idle`, or `ended`
/// resolves (the target is no longer granted: [`crate::io::revoked`]): the bytes moved, and why
/// it ended when not cleanly.
pub(crate) async fn copy_both<A, B>(
    a: &mut A,
    b: &mut B,
    idle: Duration,
    ended: impl Future<Output = String>,
) -> (u64, Option<String>)
where
    A: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    let meter = Meter::new();
    let (mut a, mut b) = (Metered::new(a, &meter), Metered::new(b, &meter));
    let reason = tokio::select! {
        copied = tokio::io::copy_bidirectional(&mut a, &mut b) => {
            copied.err().map(|e| format!("ended: {e}"))
        }
        () = meter.idle_for(idle) => Some(Meter::idle_reason(idle)),
        why = ended => Some(why),
    };
    (meter.bytes(), reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Gives `hello` once, then fails; takes every write.
    struct Failing {
        given: bool,
    }

    impl AsyncRead for Failing {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            if self.given {
                return Poll::Ready(Err(std::io::Error::other("reset")));
            }
            self.given = true;
            buf.put_slice(b"hello");
            Poll::Ready(Ok(()))
        }
    }

    impl AsyncWrite for Failing {
        fn poll_write(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<std::io::Result<usize>> {
            Poll::Ready(Ok(buf.len()))
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Poll::Ready(Ok(()))
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn a_connection_that_fails_still_counts_what_it_moved() -> std::io::Result<()> {
        let (mut near, mut far) = tokio::io::duplex(64);
        let mut failing = Failing { given: false };
        let reading = tokio::spawn(async move {
            let mut got = [0u8; 5];
            far.read_exact(&mut got).await.map(|_| got)
        });
        let (bytes, reason) =
            copy_both(&mut failing, &mut near, IDLE, std::future::pending()).await;
        assert_eq!(reading.await.map_err(std::io::Error::other)??, *b"hello");
        assert_eq!(bytes, 5);
        assert!(reason.is_some_and(|r| r.contains("reset")));
        Ok(())
    }

    #[tokio::test]
    async fn a_connection_where_nothing_moves_is_closed() -> std::io::Result<()> {
        let (mut a, mut a_peer) = tokio::io::duplex(64);
        let (mut b, _b_peer) = tokio::io::duplex(64);
        a_peer.write_all(b"ping").await?;
        let idle = Duration::from_millis(100);
        let started = Instant::now();
        let (bytes, reason) = copy_both(&mut a, &mut b, idle, std::future::pending()).await;
        assert_eq!(bytes, 4);
        assert_eq!(reason, Some(Meter::idle_reason(idle)));
        assert!(started.elapsed() >= idle);
        Ok(())
    }

    #[tokio::test]
    async fn a_connection_whose_target_is_revoked_is_closed_at_once() {
        let (mut a, _a_peer) = tokio::io::duplex(64);
        let (mut b, _b_peer) = tokio::io::duplex(64);
        let (revoke, revoked) = tokio::sync::oneshot::channel::<()>();
        let ended = async move {
            let _ = revoked.await;
            "revoked".to_owned()
        };
        let copying = tokio::spawn(async move { copy_both(&mut a, &mut b, IDLE, ended).await });
        let _ = revoke.send(());
        let (bytes, reason) = tokio::time::timeout(Duration::from_secs(5), copying)
            .await
            .expect("the copy ends when the target is revoked")
            .expect("the copy does not panic");
        assert_eq!((bytes, reason.as_deref()), (0, Some("revoked")));
    }
}
