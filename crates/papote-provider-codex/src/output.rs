//! A segment's pipes: the prompt written on stdin, which is then closed (the CLI reads its
//! prompt to the end of its input); stdout read line by line into the segment's bounded
//! channel; stderr logged with the credential removed, its tail kept for a failure's message.
//! Each read in bounded pieces.

use crate::mcp::Route;
use crate::parse::{Parsed, Parser};
use crate::segment::Item;
use std::sync::{Arc, Mutex};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
};
use tokio::sync::mpsc;

/// The longest stdout line read; a longer one ends the segment.
const MAX_LINE: usize = 4 * 1024 * 1024;

/// How much of stderr is kept for a failure's message.
const STDERR_TAIL: usize = 8 * 1024;

/// The most of stderr read at once: a line with no end is cut into pieces this long.
const MAX_STDERR_LINE: u64 = 8 * 1024;

/// Writes the prompt, then closes stdin: the CLI starts once its input has ended.
pub(crate) async fn write_prompt<W: AsyncWrite + Unpin>(mut stdin: W, prompt: String) {
    if stdin.write_all(prompt.as_bytes()).await.is_ok() {
        let _ = stdin.flush().await;
    }
    let _ = stdin.shutdown().await;
}

/// Reads the CLI's stdout into the channel, waiting while it is full. A call is announced to
/// the route once its `item.started` is queued, so the endpoint's request for it is matched
/// after it. A line over [`MAX_LINE`] is [`Item::TooLong`]; a read error is an end.
pub(crate) async fn read_stdout<R: AsyncRead + Unpin>(
    stdout: R,
    tx: mpsc::Sender<Item>,
    route: Arc<Route>,
    parser: Parser,
) {
    let mut reader = BufReader::new(stdout);
    loop {
        let line = match read_line(&mut reader).await {
            Ok(Line::Read(line)) => line,
            Ok(Line::TooLong) => {
                let _ = tx.send(Item::TooLong).await;
                return;
            }
            Ok(Line::End) | Err(_) => break,
        };
        let Some(parsed) = parser.line(&String::from_utf8_lossy(&line)) else {
            continue;
        };
        let call = match &parsed {
            Parsed::ToolUse { id, name, input } => Some((id.clone(), name.clone(), input.clone())),
            _ => None,
        };
        if tx.send(Item::Line(parsed)).await.is_err() {
            return;
        }
        if let Some((id, name, input)) = call {
            route.seen.add(&id, &name, &input);
        }
    }
    let _ = tx.send(Item::Eof).await;
}

enum Line {
    Read(Vec<u8>),
    TooLong,
    End,
}

/// One line without its end; [`Line::TooLong`] as soon as it passes [`MAX_LINE`].
async fn read_line<R: AsyncBufRead + Unpin>(r: &mut R) -> std::io::Result<Line> {
    let mut line = Vec::new();
    loop {
        let buf = r.fill_buf().await?;
        if buf.is_empty() {
            return Ok(if line.is_empty() {
                Line::End
            } else {
                Line::Read(line)
            });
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
            while matches!(line.last(), Some(b'\n' | b'\r')) {
                line.pop();
            }
            return Ok(Line::Read(line));
        }
    }
}

/// Logs the CLI's stderr, credential removed, and keeps its last [`STDERR_TAIL`] bytes. The
/// credential is only in the CLI's environment; it is removed in case the CLI ever prints it.
pub(crate) async fn keep_stderr<R: AsyncRead + Unpin>(
    source: R,
    tail: Arc<Mutex<Vec<u8>>>,
    credential: String,
) {
    let mut reader = BufReader::new(source);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut reader)
            .take(MAX_STDERR_LINE)
            .read_until(b'\n', &mut buf)
            .await
        {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line
            .trim_end_matches(['\n', '\r'])
            .replace(credential.as_str(), "<credential>");
        eprintln!("papote-server: codex: {line}");
        let mut kept = tail.lock().unwrap_or_else(|p| p.into_inner());
        kept.extend_from_slice(line.as_bytes());
        kept.push(b'\n');
        let extra = kept.len().saturating_sub(STDERR_TAIL);
        kept.drain(..extra);
    }
}
