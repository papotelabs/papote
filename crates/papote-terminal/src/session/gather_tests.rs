//! The gather, on paused time: a lone write goes out at once, a stream is gathered up to the
//! deadline or the chunk's size, and the end met while gathering loses nothing.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::*;
use tokio::io::{AsyncWriteExt, DuplexStream};

fn pipe(max: usize) -> (DuplexStream, Chunks<DuplexStream>) {
    let (tx, rx) = tokio::io::duplex(1 << 16);
    (tx, Chunks::new(rx, max))
}

async fn chunk(chunks: &mut Chunks<DuplexStream>) -> Option<Vec<u8>> {
    chunks.next().await.map(<[u8]>::to_vec)
}

#[tokio::test(start_paused = true)]
async fn output_that_is_not_streaming_goes_out_at_once() {
    let (mut tx, mut chunks) = pipe(64);
    tx.write_all(b"first").await.unwrap();
    let start = Instant::now();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"first"[..]));
    // A pause longer than the burst gap: the next write is an echo, not a stream.
    tokio::time::sleep(BURST_GAP * 10).await;
    tx.write_all(b"echo").await.unwrap();
    let waited = Instant::now();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"echo"[..]));
    assert_eq!(
        waited.elapsed(),
        Duration::ZERO,
        "handed over without waiting"
    );
    assert!(start.elapsed() < GATHER * 10);
}

#[tokio::test(start_paused = true)]
async fn a_stream_is_gathered_until_the_deadline() {
    let (mut tx, mut chunks) = pipe(64);
    tx.write_all(b"a").await.unwrap();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"a"[..]));
    // Lines coming back to back, as the console writes them.
    tx.write_all(b"b").await.unwrap();
    let writer = tokio::spawn(async move {
        tokio::time::sleep(GATHER / 4).await;
        tx.write_all(b"c").await.unwrap();
        tokio::time::sleep(GATHER).await;
        tx.write_all(b"d").await.unwrap();
        tx
    });
    let start = Instant::now();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"bc"[..]));
    assert_eq!(start.elapsed(), GATHER, "held for the gather, no longer");
    let _tx = writer.await.unwrap();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"d"[..]));
}

#[tokio::test(start_paused = true)]
async fn a_full_chunk_goes_out_before_the_deadline() {
    let (mut tx, mut chunks) = pipe(4);
    tx.write_all(b"x").await.unwrap();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"x"[..]));
    tx.write_all(b"12").await.unwrap();
    tx.write_all(b"3456").await.unwrap();
    let start = Instant::now();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"1234"[..]));
    assert_eq!(start.elapsed(), Duration::ZERO);
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"56"[..]));
}

#[tokio::test(start_paused = true)]
async fn the_end_met_while_gathering_keeps_the_chunk_then_ends() {
    let (mut tx, mut chunks) = pipe(64);
    tx.write_all(b"a").await.unwrap();
    assert_eq!(chunk(&mut chunks).await.as_deref(), Some(&b"a"[..]));
    tx.write_all(b"last words").await.unwrap();
    drop(tx);
    assert_eq!(
        chunk(&mut chunks).await.as_deref(),
        Some(&b"last words"[..])
    );
    assert_eq!(chunk(&mut chunks).await, None);
    assert_eq!(chunk(&mut chunks).await, None, "ended for good");
}
