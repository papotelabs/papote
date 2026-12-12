//! A process's requests to the core: at most [`MAX_REQUESTS_IN_FLIGHT`] answered at once, and
//! none outlives the reader (the process ended or was killed).

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncWriteExt, BufReader};

/// Counts the answers under way: one more while each lives.
struct Live(Arc<AtomicUsize>);

impl Drop for Live {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Requests whose answers never come (a question the person never answers), counted while
/// they wait.
fn never_answered(live: &Arc<AtomicUsize>) -> Requests {
    let live = live.clone();
    Arc::new(move |_method, _params| {
        live.fetch_add(1, Ordering::SeqCst);
        let held = Live(live.clone());
        Box::pin(async move {
            let _held = held;
            std::future::pending::<crate::requests::Reply>().await
        })
    })
}

fn request(id: usize) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"grant.ask\",\"params\":{{}}}}\n")
}

#[tokio::test]
async fn a_flood_of_requests_is_refused_past_the_cap() {
    let live = Arc::new(AtomicUsize::new(0));
    let (mut plugin, host) = tokio::io::duplex(1 << 20);
    let (out, mut written) = mpsc::unbounded_channel();
    let (events, _events) = mpsc::unbounded_channel();
    let reader = tokio::spawn(read_stdout(
        BufReader::new(host),
        Pending::default(),
        Progresses::default(),
        out,
        events,
        Some(never_answered(&live)),
    ));
    let flood = MAX_REQUESTS_IN_FLIGHT + 5;
    let lines: String = (1..=flood).map(request).collect();
    plugin.write_all(lines.as_bytes()).await.unwrap();

    for _ in 0..5 {
        let reply: Value = serde_json::from_str(&written.recv().await.unwrap()).unwrap();
        assert_eq!(reply["error"]["code"], -32001, "{reply}");
        assert!(reply["id"].as_u64().unwrap() > MAX_REQUESTS_IN_FLIGHT as u64);
    }
    assert_eq!(live.load(Ordering::SeqCst), MAX_REQUESTS_IN_FLIGHT);
    reader.abort();
    let _ = reader.await;
}

#[tokio::test]
async fn the_requests_under_way_end_with_the_reader() {
    let live = Arc::new(AtomicUsize::new(0));
    let (mut plugin, host) = tokio::io::duplex(1 << 16);
    let (out, _written) = mpsc::unbounded_channel();
    let (events, _events) = mpsc::unbounded_channel();
    let reader = tokio::spawn(read_stdout(
        BufReader::new(host),
        Pending::default(),
        Progresses::default(),
        out,
        events,
        Some(never_answered(&live)),
    ));
    plugin.write_all(request(1).as_bytes()).await.unwrap();
    plugin.write_all(request(2).as_bytes()).await.unwrap();
    while live.load(Ordering::SeqCst) < 2 {
        tokio::task::yield_now().await;
    }
    // The process is killed: its supervisor aborts the reader.
    reader.abort();
    let _ = reader.await;
    assert_eq!(
        live.load(Ordering::SeqCst),
        0,
        "no request outlives the process"
    );

    // And when the process ends on its own, its stdout closes and the reader returns.
    let (mut plugin, host) = tokio::io::duplex(1 << 16);
    let (out, _written) = mpsc::unbounded_channel();
    let (events, _events) = mpsc::unbounded_channel();
    let reader = tokio::spawn(read_stdout(
        BufReader::new(host),
        Pending::default(),
        Progresses::default(),
        out,
        events,
        Some(never_answered(&live)),
    ));
    plugin.write_all(request(3).as_bytes()).await.unwrap();
    while live.load(Ordering::SeqCst) < 1 {
        tokio::task::yield_now().await;
    }
    drop(plugin);
    assert_eq!(reader.await.unwrap(), None);
    assert_eq!(live.load(Ordering::SeqCst), 0);
}
