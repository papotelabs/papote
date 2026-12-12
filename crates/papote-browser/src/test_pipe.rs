//! A client over an in-memory pipe, for the unit tests: the test plays the browser, reading
//! what the client sent and writing answers and events.

use crate::client::CdpClient;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};

/// What the client wrote, read as the browser.
pub(crate) type Reads = BufReader<ReadHalf<DuplexStream>>;
/// Where the browser writes.
pub(crate) type Writes = WriteHalf<DuplexStream>;

/// A client, the browser's ends, and the pumps (dropping them ends the channel).
pub(crate) fn client() -> (CdpClient, Reads, Writes, crate::cdp::Pumps) {
    let (ours, browser) = tokio::io::duplex(1 << 16);
    let (from_browser, to_browser) = tokio::io::split(ours);
    let (pipe, pumps) = crate::cdp::open(to_browser, from_browser);
    let (reads, writes) = tokio::io::split(browser);
    (CdpClient::new(pipe), BufReader::new(reads), writes, pumps)
}

/// The next command the client sent, as JSON.
pub(crate) async fn sent(reads: &mut Reads) -> Value {
    let mut bytes = Vec::new();
    reads.read_until(0, &mut bytes).await.expect("a command");
    bytes.pop();
    serde_json::from_slice(&bytes).expect("JSON")
}

/// Writes `message` as the browser.
pub(crate) async fn write(writes: &mut Writes, message: Value) {
    let mut bytes = message.to_string().into_bytes();
    bytes.push(0);
    writes.write_all(&bytes).await.expect("written");
}
