//! A writer that gives up on a peer that takes nothing. A long static answer is written without
//! a seat ([`crate::front`]), so what bounds it is this: once the peer has taken no byte for the
//! limit, the write fails and the connection closes. A slow link that keeps taking bytes is not
//! cut by it (the answer's whole limit still is).

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::AsyncWrite;
use tokio::time::{Instant, Sleep};

/// Writes to `inner`; a write, flush or shutdown still pending once the peer has taken no byte
/// for `limit` fails with [`io::ErrorKind::TimedOut`]. The time runs from the making and starts
/// again each time `inner` takes bytes.
pub struct IdleLimit<W> {
    inner: W,
    limit: Duration,
    idle: Pin<Box<Sleep>>,
    /// The idle time ran out (the timer is not asked again once it has answered).
    ran_out: bool,
}

impl<W> IdleLimit<W> {
    /// `inner`, given up on after `limit` without a byte taken.
    pub fn new(inner: W, limit: Duration) -> Self {
        Self {
            inner,
            limit,
            idle: Box::pin(tokio::time::sleep(limit)),
            ran_out: false,
        }
    }

    /// `step` as it is, unless it is pending and the idle time has run out.
    fn unless_idle<T>(
        &mut self,
        cx: &mut Context<'_>,
        step: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if step.is_pending() && (self.ran_out || self.idle.as_mut().poll(cx).is_ready()) {
            self.ran_out = true;
            return Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
        }
        step
    }
}

impl<W: AsyncWrite + Unpin> AsyncWrite for IdleLimit<W> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        let step = Pin::new(&mut this.inner).poll_write(cx, buf);
        if matches!(step, Poll::Ready(Ok(taken)) if taken > 0) {
            this.idle.as_mut().reset(Instant::now() + this.limit);
            this.ran_out = false;
        }
        this.unless_idle(cx, step)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let step = Pin::new(&mut this.inner).poll_flush(cx);
        this.unless_idle(cx, step)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let step = Pin::new(&mut this.inner).poll_shutdown(cx);
        this.unless_idle(cx, step)
    }
}

#[cfg(test)]
#[path = "idle_write_tests.rs"]
mod tests;
