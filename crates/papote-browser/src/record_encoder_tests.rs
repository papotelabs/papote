//! The encoder page on a real engine: however much video it holds, one answer of it stays far
//! below what a message may carry ([`crate::MAX_MESSAGE`]). On Windows a browser must be found;
//! elsewhere a machine with none skips, saying so.

use super::*;
use crate::{BrowserError, BrowserService, EngineConfig, MAX_MESSAGE};

/// A started engine on a fresh profile in `data`, and a client of it.
async fn engine(data: &tempfile::TempDir) -> Option<(BrowserService, CdpClient)> {
    let service = BrowserService::new(EngineConfig::new(data.path()));
    match service.start().await {
        Ok(info) => Some((service, CdpClient::new(info.cdp))),
        Err(e @ BrowserError::NotFound { .. }) if !cfg!(windows) => {
            println!("skipped: {e}");
            None
        }
        Err(e) => panic!("the engine did not start: {e}"),
    }
}

#[tokio::test]
async fn a_large_film_is_taken_in_answers_far_below_the_message_limit() {
    let data = tempfile::tempdir().expect("data");
    let Some((service, client)) = engine(&data).await else {
        return;
    };
    let mut encoder = PageEncoder::create(&client)
        .await
        .expect("the encoder page");
    // More than a message may carry, as minutes of a busy page left in the page would be.
    const HELD: usize = 40 * 1024 * 1024;
    let held =
        format!("window.__film.blobs.push(new Blob([new Uint8Array({HELD}).fill(7)])); 'held'");
    encoder.eval(held).await.expect("the film is held");
    let (mut total, mut answers) = (0usize, 0u32);
    loop {
        let Taken { bytes, more } = encoder.take().await.expect("a take within the limit");
        // Its base64, what the answer carries, is a quarter of the limit at most.
        assert!(
            bytes.len() / 3 * 4 <= MAX_MESSAGE / 4,
            "{} bytes",
            bytes.len()
        );
        assert!(bytes.iter().all(|&b| b == 7), "the film's own bytes");
        total += bytes.len();
        answers += 1;
        if !more {
            break;
        }
    }
    let Taken { bytes, more } = encoder.take().await.expect("an empty take");
    assert!(bytes.is_empty() && !more, "nothing is left");
    assert_eq!(total, HELD, "the whole film comes, in {answers} answers");
    assert!(answers > 1);
    encoder.close().await;
    let _ = service.stop().await;
}
