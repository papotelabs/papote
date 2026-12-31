//! A plugin that serves one call at a time, for [`super::fake::FakePlugins`]: what a WASM
//! backend's runner does (`papote-plugin-runner`'s `serve` hands the component one message at a
//! time), while the host's timeout of each call counts from when the core sent it. A call queued
//! behind others spends part of its time waiting its turn.
//!
//! Time here is the fake's own: each call served moves its clock on by the cost set, and a call
//! whose answer comes later than its timeout after it was sent fails as the host's would.

use super::PluginError;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context, Poll};
use std::time::Duration;

/// Off until [`OneAtATime::start`].
#[derive(Debug, Default)]
pub struct OneAtATime {
    /// How long each call takes once its turn comes; `None`: calls answer at once.
    cost: Mutex<Option<Duration>>,
    /// The fake's clock: the time served so far.
    clock: Mutex<Duration>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl OneAtATime {
    /// From now on each handler call made under a timeout takes `cost`, one after the other.
    pub fn start(&self, cost: Duration) {
        *lock(&self.cost) = Some(cost);
    }

    /// Serves `handler`, sent now under `timeout`: waits its turn behind the calls sent before
    /// it, then takes the cost. `Err` when its answer would come past `timeout` from its send.
    pub(super) async fn serve(&self, handler: &str, timeout: Duration) -> Result<(), PluginError> {
        let Some(cost) = *lock(&self.cost) else {
            return Ok(());
        };
        let sent = *lock(&self.clock);
        // The calls made at once are all sent before the first one is served.
        YieldOnce(false).await;
        let answered = {
            let mut clock = lock(&self.clock);
            *clock += cost;
            *clock
        };
        if answered - sent > timeout {
            let secs = timeout.as_secs();
            return Err(PluginError::Timeout(format!(
                "{handler} got no answer within {secs} s"
            )));
        }
        Ok(())
    }
}

/// Pending once, then ready: lets the other futures polled with this one run first.
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}
