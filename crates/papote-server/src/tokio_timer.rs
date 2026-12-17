//! The engine's [`Timer`] on the server's runtime: what bounds a `papote.send_message` wait.

use papote_core::time::{Sleep, Timer};
use std::time::Duration;

/// Sleeps on Tokio's clock.
pub(crate) struct TokioTimer;

impl Timer for TokioTimer {
    fn sleep(&self, duration: Duration) -> Sleep {
        Box::pin(tokio::time::sleep(duration))
    }
}
