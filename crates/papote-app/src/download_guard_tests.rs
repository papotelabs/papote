//! Hostile tests of the download bounds, on tokio's paused clock: downloads are futures fed
//! by a fake host, no network.

use super::*;

const CAP: u64 = 1000;
const STALL: Duration = Duration::from_secs(60);
const OVERALL: Duration = Duration::from_secs(3600);

/// A fake download: `chunks` of bytes, each after `gap`, reported to `meter` with `total`,
/// then the bytes received; or never ending once the chunks run out, when `hang`.
async fn host(
    mut meter: Meter,
    chunks: Vec<usize>,
    total: Option<u64>,
    gap: Duration,
    hang: bool,
) -> u64 {
    for len in chunks {
        tokio::time::sleep(gap).await;
        meter.chunk(len, total);
    }
    if hang {
        std::future::pending::<()>().await;
    }
    meter.done()
}

async fn run(
    chunks: Vec<usize>,
    total: Option<u64>,
    gap: Duration,
    hang: bool,
) -> Result<u64, String> {
    let (meter, watch) = watch_with(CAP, STALL, OVERALL);
    watch.run(host(meter, chunks, total, gap, hang)).await
}

#[tokio::test(start_paused = true)]
async fn a_download_within_the_bounds_ends_with_its_own_result() {
    let got = run(
        vec![400, 400, 200],
        Some(1000),
        Duration::from_secs(1),
        false,
    )
    .await;
    assert_eq!(got, Ok(1000));
    let got = run(vec![300; 3], None, Duration::from_secs(1), false).await;
    assert_eq!(got, Ok(900));
}

#[tokio::test(start_paused = true)]
async fn more_than_the_cap_is_refused_even_unannounced() {
    let err = run(vec![600, 600], None, Duration::from_secs(1), true)
        .await
        .unwrap_err();
    assert!(err.contains("larger than"), "{err}");
}

#[tokio::test(start_paused = true)]
async fn an_announced_size_over_the_cap_is_refused_at_the_first_chunk() {
    let err = run(vec![1], Some(CAP + 1), Duration::from_secs(1), true)
        .await
        .unwrap_err();
    assert!(err.contains("announced"), "{err}");
}

#[tokio::test(start_paused = true)]
async fn more_bytes_than_announced_are_refused() {
    let err = run(vec![100, 100], Some(150), Duration::from_secs(1), true)
        .await
        .unwrap_err();
    assert!(err.contains("more than the 150 bytes"), "{err}");
}

#[tokio::test(start_paused = true)]
async fn a_host_that_never_answers_stalls_into_an_error() {
    let err = run(vec![], None, Duration::ZERO, true).await.unwrap_err();
    assert!(err.contains("no data arrived for 60 seconds"), "{err}");
}

#[tokio::test(start_paused = true)]
async fn a_host_that_stops_midway_stalls_into_an_error() {
    let err = run(vec![10, 10], Some(500), Duration::from_secs(5), true)
        .await
        .unwrap_err();
    assert!(err.contains("(20 bytes received)"), "{err}");
}

#[tokio::test(start_paused = true)]
async fn steady_slow_bytes_keep_the_download_alive() {
    // Each gap is under the stall limit; together they are far over it.
    let got = run(vec![1; 10], None, Duration::from_secs(50), false).await;
    assert_eq!(got, Ok(10));
}

#[tokio::test(start_paused = true)]
async fn a_trickle_under_the_stall_limit_still_ends_at_the_overall_limit() {
    let err = run(vec![1; 200], None, Duration::from_secs(59), false)
        .await
        .unwrap_err();
    assert!(err.contains("longer than 60 minutes"), "{err}");
}

#[tokio::test(start_paused = true)]
async fn a_stop_wins_over_a_download_that_ends_at_once() {
    let (mut meter, watch) = watch_with(CAP, STALL, OVERALL);
    let err = watch
        .run(async move {
            meter.chunk(5000, None);
            5000
        })
        .await
        .unwrap_err();
    assert!(err.contains("larger than"), "{err}");
}

#[test]
fn the_real_bounds_are_papotes() {
    assert_eq!(MAX_INSTALLER_BYTES, 512 * 1024 * 1024);
    let (meter, watch) = watch();
    assert_eq!(
        (meter.cap, watch.stall, watch.overall),
        (MAX_INSTALLER_BYTES, STALL_TIMEOUT, DOWNLOAD_TIMEOUT)
    );
}
