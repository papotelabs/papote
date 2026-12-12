//! What goes out on one connection, bounded.
//!
//! The hub sends a patch to every subscriber as it publishes, without waiting on any of them.
//! A client that stops reading (a frozen window, a stalled socket) would otherwise make its
//! queue grow with every streamed token for as long as the connection lives. The queue holds
//! at most [`OUTBOX_CAPACITY`] messages; once full, the connection is closed
//! ([`Outbox::overflowed`]) rather than patches dropped, which would leave the client's copy
//! wrong under a `seq` it believes in. The shell reconnects and subscribes again, from a fresh
//! snapshot.

use std::sync::Arc;
use tokio::sync::Notify;
use tokio::sync::mpsc::{self, Receiver, error::TrySendError};

/// How many messages may wait for one client. A few minutes of streaming to several topics at
/// once, far more than a client that reads ever lets pile up.
pub const OUTBOX_CAPACITY: usize = 8192;

/// The sending end of one connection's queue of JSON texts. Clones share the queue.
#[derive(Clone, Debug)]
pub struct Outbox {
    tx: mpsc::Sender<String>,
    overflow: Arc<Notify>,
}

/// The message was not queued: the connection is closed, or closing because its client stopped
/// reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

impl Outbox {
    /// A queue of `capacity` messages, and its receiving end for the connection's writer.
    pub fn new(capacity: usize) -> (Self, Receiver<String>) {
        let (tx, rx) = mpsc::channel(capacity);
        let outbox = Self {
            tx,
            overflow: Arc::new(Notify::new()),
        };
        (outbox, rx)
    }

    /// Queues `text` without waiting. A full queue signals [`Outbox::overflowed`], once
    /// for good, and is [`Gone`], as a closed one is.
    pub fn send(&self, text: String) -> Result<(), Gone> {
        match self.tx.try_send(text) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                // A permit is kept when nobody waits yet, so the signal is never missed.
                self.overflow.notify_one();
                Err(Gone)
            }
            Err(TrySendError::Closed(_)) => Err(Gone),
        }
    }

    /// Resolves once a send found the queue full: the connection should close.
    pub async fn overflowed(&self) {
        self.overflow.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_full_outbox_refuses_and_says_it_overflowed() {
        let (outbox, mut rx) = Outbox::new(2);
        assert_eq!(outbox.send("a".into()), Ok(()));
        assert_eq!(outbox.send("b".into()), Ok(()));
        assert_eq!(outbox.send("c".into()), Err(Gone));
        // The signal was raised before anyone waited on it.
        tokio::time::timeout(std::time::Duration::from_secs(1), outbox.overflowed())
            .await
            .unwrap();
        assert_eq!(rx.recv().await.as_deref(), Some("a"));
    }

    #[test]
    fn a_closed_outbox_is_gone() {
        let (outbox, rx) = Outbox::new(2);
        drop(rx);
        assert_eq!(outbox.send("a".into()), Err(Gone));
    }
}
