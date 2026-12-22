//! A segment's stdin: the lines written to `claude` ([`Feed`], [`write_stdin`]).

use crate::input::user_line;
use papote_core::outside::{SegmentImage, SegmentInbox};
use papote_core::provider::{ProviderError, ProviderErrorKind};
use std::sync::Mutex;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

fn unavailable(message: &str) -> ProviderError {
    ProviderError::new(ProviderErrorKind::Unavailable, message)
}

/// The lines of a segment's stdin: the prompt's, then each message the person queued while it
/// runs. Its sender is dropped, closing stdin, once `claude`'s result came and every message
/// written was read.
pub(crate) struct Feed(Mutex<FeedState>);

struct FeedState {
    /// To the writer of stdin; `None` once closed.
    lines: Option<mpsc::UnboundedSender<Vec<u8>>>,
    /// The person's messages written after the prompt.
    written: usize,
}

impl Feed {
    pub(crate) fn new(lines: mpsc::UnboundedSender<Vec<u8>>) -> Self {
        Self(Mutex::new(FeedState {
            lines: Some(lines),
            written: 0,
        }))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FeedState> {
        // The state stays whole even if a holder panicked.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Closes stdin when `echoed` covers every message written: whether it closed.
    pub(crate) fn close_if_read(&self, echoed: usize) -> bool {
        let mut state = self.state();
        if state.written > echoed {
            return false;
        }
        state.lines = None;
        true
    }
}

impl SegmentInbox for Feed {
    fn send(&self, text: String, images: Vec<SegmentImage>) -> Result<(), ProviderError> {
        let mut state = self.state();
        let Some(lines) = &state.lines else {
            return Err(unavailable(
                "Claude Code's segment is ending and takes no more messages",
            ));
        };
        lines
            .send(user_line(text, &images))
            .map_err(|_| unavailable("Claude Code's input is closed"))?;
        state.written += 1;
        Ok(())
    }
}

/// Writes each line of `lines` on `claude`'s stdin, in order, then closes stdin once the
/// segment drops the sender: `-p` ends after its result only once its input has ended.
pub(crate) async fn write_stdin<W: AsyncWrite + Unpin>(
    mut stdin: W,
    mut lines: mpsc::UnboundedReceiver<Vec<u8>>,
) {
    while let Some(line) = lines.recv().await {
        if stdin.write_all(&line).await.is_err() || stdin.flush().await.is_err() {
            return;
        }
    }
    let _ = stdin.shutdown().await;
}
