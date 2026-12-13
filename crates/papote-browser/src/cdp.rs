//! The engine's debugging channel: CDP over the pipe Chromium opens with
//! `--remote-debugging-pipe`, reading descriptor 3 and writing descriptor 4, each message a
//! JSON text ended by a NUL byte.
//!
//! A pipe, not a port: only the core holds the other ends, so no other program of the machine,
//! of this user or another, can reach the channel that controls the signed-in profile (the
//! Browser plugin page's threat model). This is the transport piece 2's CDP client is built on;
//! it neither reads nor numbers the messages.

use crate::BrowserError;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;

/// The largest message read from the browser. A screenshot travels as base64 inside one
/// message: at most 1568 px a side, even an incompressible PNG is about 13 MiB of base64, so
/// this leaves room; `read`'s text is cut in the page. A longer message (a page logging a
/// string of hundreds of megabytes) is skipped, never held: with [`QUEUE`] messages queued the
/// core holds at most this much per message.
pub const MAX_MESSAGE: usize = 32 * 1024 * 1024;
/// Messages queued each way before a sender or the browser waits.
const QUEUE: usize = 256;
/// The size of one read from the pipe.
const CHUNK: usize = 64 * 1024;

/// One engine's CDP channel. Cheap to clone; every clone is the same channel. It ends when the
/// browser closes its end (it exited) or the engine is stopped: [`CdpPipe::send`] then fails and
/// [`CdpPipe::recv`] answers `None`.
///
/// Only for the core's own client: it controls the signed-in profile, so it is never given to a
/// plugin.
#[derive(Debug, Clone)]
pub struct CdpPipe {
    outgoing: mpsc::Sender<String>,
    incoming: Arc<Mutex<mpsc::Receiver<String>>>,
}

impl CdpPipe {
    /// Sends one message, a CDP command as JSON text. Waits while the browser is slow to read.
    /// A message holding a NUL is refused: the NUL ends a message on the pipe.
    pub async fn send(&self, message: String) -> Result<(), BrowserError> {
        if message.contains('\0') {
            return Err(BrowserError::BadMessage);
        }
        self.outgoing
            .send(message)
            .await
            .map_err(|_| BrowserError::ChannelClosed)
    }

    /// The next message from the browser (an answer or an event, as JSON text, without its
    /// NUL), in the order the browser wrote them; `None` once the channel has ended. Meant for
    /// one reader, the client that routes answers and events: concurrent callers take turns,
    /// each getting different messages.
    pub async fn recv(&self) -> Option<String> {
        self.incoming.lock().await.recv().await
    }
}

/// The tasks that move bytes between a [`CdpPipe`] and the browser's pipes. Aborting them ends
/// the channel.
#[derive(Debug)]
pub(crate) struct Pumps {
    reader: JoinHandle<()>,
    writer: JoinHandle<()>,
}

impl Pumps {
    pub(crate) fn abort(&self) {
        self.reader.abort();
        self.writer.abort();
    }

    /// Aborts both tasks and waits until they are gone: once this answers, the channel refuses
    /// a send and its reader gets the end. An abort alone only asks; a task still alive a moment
    /// later keeps the queue open.
    pub(crate) async fn end(self) {
        self.abort();
        // Cancelled, or ended on its own before: gone either way.
        let _ = self.reader.await;
        let _ = self.writer.await;
    }
}

/// Opens the channel over `to_browser` (the browser's descriptor 3) and `from_browser` (its 4).
pub(crate) fn open<W, R>(to_browser: W, from_browser: R) -> (CdpPipe, Pumps)
where
    W: AsyncWrite + Unpin + Send + 'static,
    R: AsyncRead + Unpin + Send + 'static,
{
    let (outgoing, to_write) = mpsc::channel(QUEUE);
    let (read, incoming) = mpsc::channel(QUEUE);
    let pumps = Pumps {
        reader: tokio::spawn(read_messages(from_browser, read)),
        writer: tokio::spawn(write_messages(to_browser, to_write)),
    };
    let pipe = CdpPipe {
        outgoing,
        incoming: Arc::new(Mutex::new(incoming)),
    };
    (pipe, pumps)
}

/// Writes each queued message and its NUL, until the queue or the pipe closes.
async fn write_messages<W: AsyncWrite + Unpin>(mut pipe: W, mut queue: mpsc::Receiver<String>) {
    while let Some(message) = queue.recv().await {
        let mut bytes = message.into_bytes();
        bytes.push(0);
        if pipe.write_all(&bytes).await.is_err() || pipe.flush().await.is_err() {
            return;
        }
    }
}

/// Splits what the browser writes at each NUL and queues each message, until the pipe ends,
/// fails, or nobody holds the channel any more. A message longer than [`MAX_MESSAGE`] is
/// skipped to its NUL, never held whole: when it is an answer (its text starts with its `id`)
/// the caller gets an error in its place at once, else (an event) it is dropped. The channel
/// stays open, so a page logging a huge string does not stop every other page.
async fn read_messages<R: AsyncRead + Unpin>(mut pipe: R, queue: mpsc::Sender<String>) {
    let mut pending = Vec::new();
    // While skipping an oversized message: the id of the answer it is, if any.
    let mut skipping: Option<Option<u64>> = None;
    let mut chunk = vec![0u8; CHUNK];
    loop {
        let n = match pipe.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        let mut rest = &chunk[..n];
        while let Some(end) = rest.iter().position(|&b| b == 0) {
            let message = finished_message(&mut skipping, &mut pending, &rest[..end]);
            rest = &rest[end + 1..];
            if let Some(message) = message
                && queue.send(message).await.is_err()
            {
                return;
            }
        }
        if skipping.is_none() {
            pending.extend_from_slice(rest);
            if pending.len() > MAX_MESSAGE {
                skipping = Some(answer_id(&pending));
                pending = Vec::new();
            }
        }
    }
}

/// The message that ends with `tail` (the bytes before a NUL), if any: the error standing for an
/// oversized answer, the text of a whole message, or nothing for an oversized event.
fn finished_message(
    skipping: &mut Option<Option<u64>>,
    pending: &mut Vec<u8>,
    tail: &[u8],
) -> Option<String> {
    if let Some(answer) = skipping.take() {
        return answer.map(too_large);
    }
    pending.extend_from_slice(tail);
    let bytes = std::mem::take(pending);
    if bytes.len() > MAX_MESSAGE {
        answer_id(&bytes).map(too_large)
    } else {
        Some(text_of(bytes))
    }
}

/// The message's bytes as text, reusing them when they are UTF-8 (the browser's always are).
fn text_of(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// The id of the answer `start` begins: Chromium writes an answer `{"id":N,…`.
fn answer_id(start: &[u8]) -> Option<u64> {
    let rest = start.strip_prefix(b"{\"id\":")?;
    let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    std::str::from_utf8(&rest[..digits]).ok()?.parse().ok()
}

/// The error answer that stands for the oversized answer `id`.
fn too_large(id: u64) -> String {
    let message = format!(
        "the browser's answer was over {} MiB, more than Papote reads",
        MAX_MESSAGE / (1024 * 1024)
    );
    serde_json::json!({ "id": id, "error": { "code": -32000, "message": message } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn messages_are_split_at_each_nul_and_written_with_one() {
        let (ours, browser) = tokio::io::duplex(16);
        let (from_browser, to_browser) = tokio::io::split(ours);
        let (pipe, _pumps) = open(to_browser, from_browser);
        let (mut browser_reads, mut browser_writes) = tokio::io::split(browser);

        // Split across small writes, two in one write, an empty one.
        for part in [
            &b"{\"id\":1,"[..],
            b"\"result\":{}}\0{\"a\":2}\0",
            b"\0",
            b"{\"b\"",
        ] {
            browser_writes.write_all(part).await.expect("write");
        }
        assert_eq!(
            pipe.recv().await.as_deref(),
            Some("{\"id\":1,\"result\":{}}")
        );
        assert_eq!(pipe.recv().await.as_deref(), Some("{\"a\":2}"));
        assert_eq!(pipe.recv().await.as_deref(), Some(""));
        drop(browser_writes);

        pipe.send("{\"id\":3}".to_owned()).await.expect("send");
        let mut sent = [0u8; 9];
        browser_reads.read_exact(&mut sent).await.expect("read");
        assert_eq!(&sent, b"{\"id\":3}\0");
        assert!(matches!(
            pipe.send("a\0b".to_owned()).await,
            Err(BrowserError::BadMessage)
        ));
    }

    #[tokio::test]
    async fn the_channel_ends_when_the_browser_closes_its_end() {
        let (ours, browser) = tokio::io::duplex(64);
        let (from_browser, to_browser) = tokio::io::split(ours);
        let (pipe, _pumps) = open(to_browser, from_browser);
        let (_, mut browser_writes) = tokio::io::split(browser);
        browser_writes
            .write_all(b"{\"x\":1}\0{\"cut")
            .await
            .expect("write");
        drop(browser_writes);
        assert_eq!(pipe.recv().await.as_deref(), Some("{\"x\":1}"));
        assert_eq!(pipe.recv().await, None, "a message cut short is dropped");
    }

    #[tokio::test]
    async fn an_oversized_message_is_skipped_and_its_caller_told() {
        let (ours, browser) = tokio::io::duplex(1 << 16);
        let (from_browser, to_browser) = tokio::io::split(ours);
        let (pipe, _pumps) = open(to_browser, from_browser);
        let (_, mut browser_writes) = tokio::io::split(browser);
        let huge = "a".repeat(MAX_MESSAGE + 1);
        tokio::spawn(async move {
            let mut out = Vec::new();
            out.extend_from_slice(b"{\"id\":7,\"result\":\"");
            out.extend_from_slice(huge.as_bytes());
            out.extend_from_slice(b"\"}\0{\"method\":\"Runtime.consoleAPICalled\",\"params\":\"");
            out.extend_from_slice(huge.as_bytes());
            out.extend_from_slice(b"\"}\0{\"id\":8,\"result\":{}}\0");
            browser_writes.write_all(&out).await.expect("write");
        });
        let told: serde_json::Value =
            serde_json::from_str(&pipe.recv().await.expect("the error")).expect("JSON");
        assert_eq!(told["id"], 7);
        assert!(
            told["error"]["message"]
                .as_str()
                .unwrap_or_else(|| panic!("an error: {told}"))
                .contains("MiB")
        );
        // The event is dropped; the channel still carries the next answer.
        assert_eq!(
            pipe.recv().await.as_deref(),
            Some("{\"id\":8,\"result\":{}}")
        );
    }
}
