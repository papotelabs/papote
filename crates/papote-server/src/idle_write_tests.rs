//! Time is paused: a wait of the code under test ends the moment nothing else can run, so each
//! test sees exactly when the writer gave up.

use super::*;
use crate::http::{Policy, Response, write_response_paced};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const STALL: Duration = Duration::from_secs(20);
/// An answer far longer than the pipe between the two ends takes (1 KiB).
const LEN: usize = 16 * 1024;

fn policy() -> Policy {
    Policy {
        csp: "default-src 'self'".to_owned(),
        hsts: false,
    }
}

fn answer() -> Response {
    Response::new(200, "application/octet-stream", vec![7u8; LEN])
}

/// Whether `took` is `expected`, to the timer's own rounding (a few milliseconds).
fn about(took: Duration, expected: Duration) -> bool {
    took >= expected && took < expected + Duration::from_millis(50)
}

/// A peer that takes `chunk` bytes every `every`, to the end; answers how many it took.
fn slow_reader(
    mut peer: DuplexStream,
    chunk: usize,
    every: Duration,
) -> tokio::task::JoinHandle<usize> {
    tokio::spawn(async move {
        let mut taken = 0;
        let mut buf = vec![0u8; chunk];
        loop {
            tokio::time::sleep(every).await;
            match peer.read(&mut buf).await {
                Ok(0) | Err(_) => return taken,
                Ok(n) => taken += n,
            }
        }
    })
}

#[tokio::test(start_paused = true)]
async fn a_peer_that_takes_nothing_is_given_up_on_after_the_stall_not_the_whole_limit() {
    let (mut out, _peer) = tokio::io::duplex(1024);
    let started = Instant::now();
    let whole = Duration::from_secs(300);
    let written = write_response_paced(&mut out, &answer(), &policy(), STALL, whole).await;
    assert!(!written);
    assert!(about(started.elapsed(), STALL), "{:?}", started.elapsed());
}

#[tokio::test(start_paused = true)]
async fn the_stall_runs_from_the_last_byte_taken() {
    let (out, mut peer) = tokio::io::duplex(1024);
    let mut out = IdleLimit::new(out, STALL);
    let started = Instant::now();
    // The pipe takes its 1 KiB at once, then nothing: the peer reads once, 5 s in, and stops.
    let reading = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let mut buf = [0u8; 512];
        let _ = peer.read(&mut buf).await;
        // Held open, silent, until the writer has given up.
        tokio::time::sleep(Duration::from_secs(3600)).await;
        drop(peer);
    });
    let failed = out.write_all(&vec![7u8; LEN]).await.unwrap_err();
    assert_eq!(failed.kind(), io::ErrorKind::TimedOut);
    // Bytes were last taken when the peer read, 5 s in: given up on 20 s after that.
    let expected = Duration::from_secs(5) + STALL;
    assert!(
        about(started.elapsed(), expected),
        "{:?}",
        started.elapsed()
    );
    reading.abort();
}

#[tokio::test(start_paused = true)]
async fn a_slow_peer_that_keeps_taking_bytes_gets_the_whole_answer() {
    let (mut out, peer) = tokio::io::duplex(1024);
    // A little under the stall between two reads, for longer than many stalls in all.
    let reading = slow_reader(peer, 1024, STALL - Duration::from_secs(1));
    let started = Instant::now();
    let whole = Duration::from_secs(3600);
    assert!(write_response_paced(&mut out, &answer(), &policy(), STALL, whole).await);
    assert!(started.elapsed() > 10 * STALL, "{:?}", started.elapsed());
    drop(out);
    assert!(
        reading.await.unwrap_or(0) > LEN,
        "the head and the whole body"
    );
}

#[tokio::test(start_paused = true)]
async fn the_whole_limit_still_cuts_a_peer_that_only_ever_takes_a_little() {
    let (mut out, peer) = tokio::io::duplex(1024);
    // One byte every 19 s would take days: never stalled, cut at the whole limit.
    let reading = slow_reader(peer, 1, STALL - Duration::from_secs(1));
    let started = Instant::now();
    let whole = Duration::from_secs(120);
    assert!(!write_response_paced(&mut out, &answer(), &policy(), STALL, whole).await);
    assert!(about(started.elapsed(), whole), "{:?}", started.elapsed());
    reading.abort();
}

#[tokio::test(start_paused = true)]
async fn a_flush_and_a_shutdown_that_never_end_are_given_up_on_too() {
    /// Takes every byte at once; its flush and shutdown never end.
    struct Stuck;
    impl AsyncWrite for Stuck {
        fn poll_write(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            Poll::Ready(Ok(buf.len()))
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Pending
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Pending
        }
    }
    let mut out = IdleLimit::new(Stuck, STALL);
    let started = Instant::now();
    out.write_all(b"taken").await.unwrap();
    assert_eq!(
        out.flush().await.unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert!(about(started.elapsed(), STALL), "{:?}", started.elapsed());
    // Once it ran out, what is still pending fails at once.
    let again = out.shutdown().await.unwrap_err();
    assert_eq!(again.kind(), io::ErrorKind::TimedOut);
    assert!(about(started.elapsed(), STALL), "{:?}", started.elapsed());
}
