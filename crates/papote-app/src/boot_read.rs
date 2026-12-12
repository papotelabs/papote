//! Reading the sidecar's stdout while it starts: each line through
//! [`papote_core::boot::Sequence`], told to the boot [`Tracker`], up to the ready line, the
//! server's own `failed` line, or the end of its output.
//!
//! Strict on purpose, as the ready line always was: a line too long, not UTF-8, or not one of
//! the start-up lines ends the start as [`FailureKind::BadOutput`], never as a guess at a port.
//! Lines are read [`MAX_LINE`] bytes at most at a time, so a child printing without end of
//! line cannot make the app buffer without bound.

use crate::boot_status::{BootFailure, Tracker};
use papote_core::boot::{FailureKind, MAX_LINE, Next, Sequence, SequenceError};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};

/// How the start-up lines ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartUp {
    /// Ready on this port.
    Ready(u16),
    /// The server said why it could not start.
    Failed(BootFailure),
    /// The output ended before either: the server stopped.
    Ended,
}

/// Reads start-up lines from `reader` until they end, telling `tracker` each one. The API
/// version expected is this app's.
pub async fn read_start_up<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    tracker: &Tracker,
) -> Result<StartUp, BootFailure> {
    let mut sequence = Sequence::new(u64::from(papote_core::API_VERSION));
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = (&mut *reader)
            .take(MAX_LINE)
            .read_until(b'\n', &mut buf)
            .await
            .map_err(|e| {
                BootFailure::new(
                    FailureKind::Crashed,
                    format!("reading the server's output failed ({e})."),
                )
            })?;
        if n == 0 {
            return Ok(StartUp::Ended);
        }
        if !buf.ends_with(b"\n") && n as u64 >= MAX_LINE {
            return Err(bad_output("a line is too long"));
        }
        let line = std::str::from_utf8(&buf).map_err(|_| bad_output("a line is not UTF-8"))?;
        match sequence.feed(line) {
            Ok(Next::Line(line)) => tracker.server_line(&line),
            Ok(Next::Ready(port)) => return Ok(StartUp::Ready(port)),
            Ok(Next::Failed { kind, reason }) => {
                return Ok(StartUp::Failed(BootFailure::new(kind, reason)));
            }
            Err(SequenceError::WrongApi { found, expected }) => {
                return Err(BootFailure::new(
                    FailureKind::ApiMismatch,
                    format!(
                        "its server speaks API {found} and the app expects API {expected}; \
                         reinstalling Papote should fix this."
                    ),
                ));
            }
            Err(e) => return Err(bad_output(&e.to_string())),
        }
    }
}

fn bad_output(why: &str) -> BootFailure {
    BootFailure::new(
        FailureKind::BadOutput,
        format!("its server printed something other than its start-up lines ({why})."),
    )
}

#[cfg(test)]
#[path = "boot_read_hostile.rs"]
mod hostile;
