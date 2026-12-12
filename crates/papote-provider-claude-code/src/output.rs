//! Reading a segment's output: `claude`'s stdout line by line into the segment's bounded
//! channel ([`read_stdout`]), and its stderr logged with the credential removed, its tail kept
//! for a failure's message ([`keep_stderr`]). Both read in bounded pieces.

use crate::mcp::Route;
use crate::parse::{Parsed, Parser};
use crate::segment::Item;
use papote_core::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use papote_process::ChildStderr;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::sync::mpsc;

/// The longest stdout line read; a longer one ends the segment with `other`.
const MAX_LINE: usize = 4 * 1024 * 1024;

/// What a segment fails with when a line of stdout passes [`MAX_LINE`].
pub(crate) const LINE_TOO_LONG: &str = "a line of claude's output is over 4 MiB";

/// How much of stderr is kept for a failure's message.
pub(crate) const STDERR_TAIL: usize = 8 * 1024;

/// The most of stderr read at once: a line with no end is cut into pieces this long.
const MAX_STDERR_LINE: u64 = 8 * 1024;

/// Reads `claude`'s stdout into the channel, waiting while it is full. A call is marked seen
/// once its `tool_use` is queued, so the endpoint's request for it always comes after it. A
/// line over [`MAX_LINE`] is a failure (`other`), not an end of the output (wiki: Claude Code
/// provider › Events); a read error is an end.
pub(crate) async fn read_stdout<R: AsyncRead + Unpin>(
    stdout: R,
    tx: mpsc::Sender<Item>,
    route: Arc<Route>,
) {
    let mut reader = BufReader::new(stdout);
    let mut parser = Parser::default();
    loop {
        let line = match read_line(&mut reader).await {
            Ok(Line::Read(line)) => line,
            Ok(Line::TooLong) => {
                let failure = ProviderError::new(ProviderErrorKind::Other, LINE_TOO_LONG);
                let _ = tx.send(Item::Parsed(Parsed::Failed(failure))).await;
                return;
            }
            Ok(Line::End) | Err(_) => break,
        };
        let text = String::from_utf8_lossy(&line);
        // A clock before 1970 is no reason to stop reading: `now` only times a rate-limit wait.
        let now = unix_now().unwrap_or(0);
        for parsed in parser.feed(&text, now) {
            let call = match &parsed {
                Parsed::Model(ProviderEvent::ToolCall { id, .. }) => Some(id.clone()),
                _ => None,
            };
            if tx.send(Item::Parsed(parsed)).await.is_err() {
                return;
            }
            if let Some(id) = call {
                route.seen.add(&id);
            }
        }
    }
    let _ = tx.send(Item::Eof).await;
}

/// What [`read_line`] read.
enum Line {
    /// A line, without its end.
    Read(Vec<u8>),
    /// A line over [`MAX_LINE`], read no further.
    TooLong,
    /// The end of the stream.
    End,
}

/// One line without its end; [`Line::TooLong`] as soon as it passes [`MAX_LINE`].
async fn read_line<R: AsyncBufRead + Unpin>(r: &mut R) -> std::io::Result<Line> {
    let mut line = Vec::new();
    loop {
        let buf = r.fill_buf().await?;
        if buf.is_empty() {
            return Ok(end_of_stream(line));
        }
        let (taken, done) = match buf.iter().position(|b| *b == b'\n') {
            Some(i) => (i + 1, true),
            None => (buf.len(), false),
        };
        line.extend_from_slice(&buf[..taken]);
        r.consume(taken);
        if line.len() > MAX_LINE {
            return Ok(Line::TooLong);
        }
        if done {
            return Ok(Line::Read(without_end(line)));
        }
    }
}

/// What the stream's end leaves: [`Line::End`], or the last line when it had no newline.
fn end_of_stream(line: Vec<u8>) -> Line {
    if line.is_empty() {
        Line::End
    } else {
        Line::Read(line)
    }
}

/// `line` without its trailing newline and carriage returns.
fn without_end(mut line: Vec<u8>) -> Vec<u8> {
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    line
}

/// Logs claude's stderr, credential removed, and keeps its last [`STDERR_TAIL`] bytes.
pub(crate) async fn keep_stderr(
    stderr: ChildStderr,
    tail: Arc<Mutex<Vec<u8>>>,
    credential: String,
) {
    keep_lines(stderr, &tail, &credential).await;
}

/// Reads `source` in pieces of at most [`MAX_STDERR_LINE`] bytes (up to a newline), so a
/// stream with no newline cannot grow the buffer without end: a longer line is logged and kept
/// as several. A piece cut short holds back its end when that may begin the credential, so a
/// credential across two pieces is still removed; what is held back when the stream ends is a
/// part of the credential, dropped, never logged.
pub(crate) async fn keep_lines<R: AsyncRead + Unpin>(
    source: R,
    tail: &Mutex<Vec<u8>>,
    credential: &str,
) {
    let mut reader = BufReader::new(source);
    let mut buf = Vec::new();
    loop {
        match (&mut reader)
            .take(MAX_STDERR_LINE)
            .read_until(b'\n', &mut buf)
            .await
        {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let held = if buf.ends_with(b"\n") {
            0
        } else {
            held_back(&buf, credential.as_bytes())
        };
        let carried = buf.split_off(buf.len() - held);
        if buf.is_empty() {
            buf = carried;
            continue;
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\n', '\r']);
        let line = if credential.is_empty() {
            line.to_owned()
        } else {
            line.replace(credential, "<credential>")
        };
        buf = carried;
        eprintln!("papote-server: claude: {line}");
        let mut kept = tail.lock().unwrap_or_else(|p| p.into_inner());
        kept.extend_from_slice(line.as_bytes());
        kept.push(b'\n');
        let extra = kept.len().saturating_sub(STDERR_TAIL);
        kept.drain(..extra);
    }
}

/// How many bytes at the end of `piece` may be the start of `credential`: the longest of its
/// proper prefixes that `piece` ends with, after the last whole credential in it.
pub(crate) fn held_back(piece: &[u8], credential: &[u8]) -> usize {
    if credential.is_empty() {
        return 0;
    }
    let after_last = piece
        .windows(credential.len())
        .rposition(|w| w == credential)
        .map_or(0, |at| at + credential.len());
    let room = piece.len() - after_last;
    (1..credential.len())
        .rev()
        .find(|&k| k <= room && piece.ends_with(&credential[..k]))
        .unwrap_or(0)
}

pub(crate) fn unix_now() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
