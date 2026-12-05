//! The terminal's output in chunks, a burst gathered into one.
//!
//! The Windows console writes its output **one line at a time** (*measured* 2026-12-04, conhost
//! 10.0.22621: a 20 MB `type` came in 207,000 reads of 96 bytes, whatever the reader's buffer
//! or the pipe's size). Applied and sent as it comes, each line was one event and one
//! `pty.data` of the wire: 260,000 messages for 22 MB, a ninth of the time of a flood spent on
//! them, and more messages than the connection's outbox holds before flow control could pause
//! the reader. So once output is **streaming** (a read returns within [`BURST_GAP`] of the
//! last chunk), the reader keeps reading for up to [`GATHER`] or until the chunk is full, and
//! hands that over as one chunk. Output that is not streaming (a keystroke's echo, a prompt)
//! goes out at once.

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::time::{Duration, Instant};

/// A read this soon after the last chunk means the output is streaming: gather.
pub(crate) const BURST_GAP: Duration = Duration::from_millis(1);

/// The longest a streaming chunk waits to fill: a quarter of a 60 Hz frame, which the widget
/// writes at most once anyway.
pub(crate) const GATHER: Duration = Duration::from_millis(4);

/// Reads chunks of at most the buffer's size from a terminal's output.
pub(crate) struct Chunks<R> {
    reader: R,
    buf: Vec<u8>,
    /// When the last chunk was handed over.
    last: Option<Instant>,
    /// The end (or an error) was met while gathering: the chunk before it is still handed over.
    ended: bool,
}

impl<R: AsyncRead + Unpin> Chunks<R> {
    /// Chunks of at most `max` bytes.
    pub(crate) fn new(reader: R, max: usize) -> Self {
        Self {
            reader,
            buf: vec![0; max],
            last: None,
            ended: false,
        }
    }

    /// The next chunk; `None` at the end of the output, or on an error reading it, which is
    /// its end as well. Waiting for the first byte has no limit; once a chunk has bytes, it
    /// waits at most [`GATHER`] for more, and only while output is streaming.
    ///
    /// Cancel-safe as far as the reader is: the terminal's reader keeps the bytes of a read
    /// cut short by the gather's deadline for the next one.
    pub(crate) async fn next(&mut self) -> Option<&[u8]> {
        if self.ended {
            return None;
        }
        let Ok(mut filled @ 1..) = self.reader.read(&mut self.buf).await else {
            self.ended = true;
            return None;
        };
        let streaming = self.last.is_some_and(|t| t.elapsed() < BURST_GAP);
        if streaming {
            let deadline = Instant::now() + GATHER;
            while filled < self.buf.len() {
                let more = self.reader.read(&mut self.buf[filled..]);
                match tokio::time::timeout_at(deadline, more).await {
                    Ok(Ok(n @ 1..)) => filled += n,
                    Ok(_) => {
                        self.ended = true;
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        self.last = Some(Instant::now());
        Some(&self.buf[..filled])
    }
}

#[cfg(test)]
#[path = "gather_tests.rs"]
mod tests;
