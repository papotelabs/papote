//! A segment's pipes, as the CLI providers read them: the prompt written on stdin ([`write_prompt`]),
//! stdout read line by line into the segment's bounded channel ([`read_stdout`]), and stderr
//! logged with the credential removed, its tail kept for a failure's message ([`keep_lines`]).
//! Each read in bounded pieces.

use crate::seen::{Announced, Seen};
use std::sync::Mutex;
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
};
use tokio::sync::mpsc;

/// The longest stdout line read; a longer one ends the segment.
pub const MAX_LINE: usize = 4 * 1024 * 1024;

/// How much of stderr is kept for a failure's message.
pub const STDERR_TAIL: usize = 8 * 1024;

/// The most of stderr read at once: a line with no end is cut into pieces this long.
pub const MAX_STDERR_LINE: u64 = 8 * 1024;

/// Writes the prompt, then closes stdin: the CLI starts once its input has ended.
pub async fn write_prompt<W: AsyncWrite + Unpin>(mut stdin: W, prompt: String) {
    if stdin.write_all(prompt.as_bytes()).await.is_ok() {
        let _ = stdin.flush().await;
    }
    let _ = stdin.shutdown().await;
}

/// How a CLI's stdout lines become its segment's items.
pub trait Lines {
    /// What reaches the segment's channel.
    type Item;

    /// What `text` says: the item, and the call it announces when it is a tool call; `None`
    /// for a line to skip.
    fn line(&mut self, text: &str) -> Option<(Self::Item, Option<Announced>)>;

    /// The item for a line over [`MAX_LINE`].
    fn too_long(&self) -> Self::Item;

    /// The item for the end of stdout.
    fn eof(&self) -> Self::Item;
}

/// Reads the CLI's stdout into `tx`, waiting while it is full. A call is announced to `seen`
/// once its item is queued, so the endpoint's request for it is matched after it. A line over
/// [`MAX_LINE`] is [`Lines::too_long`]; a read error is an end.
pub async fn read_stdout<R: AsyncRead + Unpin, L: Lines>(
    stdout: R,
    tx: mpsc::Sender<L::Item>,
    seen: &Seen,
    mut lines: L,
) {
    let mut reader = BufReader::new(stdout);
    loop {
        let line = match read_line(&mut reader).await {
            Ok(Line::Read(line)) => line,
            Ok(Line::TooLong) => {
                let _ = tx.send(lines.too_long()).await;
                return;
            }
            Ok(Line::End) | Err(_) => break,
        };
        let Some((item, call)) = lines.line(&String::from_utf8_lossy(&line)) else {
            continue;
        };
        if tx.send(item).await.is_err() {
            return;
        }
        if let Some(Announced { id, name, input }) = call {
            seen.add(&id, &name, &input);
        }
    }
    let _ = tx.send(lines.eof()).await;
}

/// What [`read_line`] read.
pub enum Line {
    /// A line, without its end.
    Read(Vec<u8>),
    /// A line over [`MAX_LINE`], read no further.
    TooLong,
    /// The end of the stream.
    End,
}

/// One line without its end; [`Line::TooLong`] as soon as it passes [`MAX_LINE`].
pub async fn read_line<R: AsyncBufRead + Unpin>(r: &mut R) -> std::io::Result<Line> {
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

/// Reads `source` in pieces of at most [`MAX_STDERR_LINE`] bytes (up to a newline), so a
/// stream with no newline cannot grow the buffer without end: a longer line is logged and kept
/// as several. A piece cut short holds back its end when that may begin the credential, so a
/// credential across two pieces is still removed; what is held back when the stream ends is a
/// part of the credential, dropped, never logged. Each line is logged as `papote-server:
/// <cli>: <line>` and its last [`STDERR_TAIL`] bytes are kept in `tail`.
pub async fn keep_lines<R: AsyncRead + Unpin>(
    cli: &str,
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
        eprintln!("papote-server: {cli}: {line}");
        let mut kept = crate::lock(tail);
        kept.extend_from_slice(line.as_bytes());
        kept.push(b'\n');
        let extra = kept.len().saturating_sub(STDERR_TAIL);
        kept.drain(..extra);
    }
}

/// How many bytes at the end of `piece` may be the start of `credential`: the longest of its
/// proper prefixes that `piece` ends with, after the last whole credential in it.
pub fn held_back(piece: &[u8], credential: &[u8]) -> usize {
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

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
