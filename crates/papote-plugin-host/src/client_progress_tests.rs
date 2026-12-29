//! The wait of a handler call that reports progress: each report moves the deadline, silence
//! and the cap end it, and reports reach the sink at most 4 a second, the newest last.
//!
//! On tokio's paused clock, which the wait and the reports of these tests share: on the real
//! one, a test thread held up for a window made a report late and the call silent.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use std::pin::Pin;
use std::sync::Mutex as StdMutex;
use std::task::Poll;

fn report(n: f64) -> Value {
    json!({ "progressToken": 7, "progress": n, "total": 10 })
}

/// A wait on message 7 of `window` and `cap`, its sink recording what it got.
fn setup(
    window_ms: u64,
    cap_ms: u64,
) -> (
    Progresses,
    ProgressWait,
    Arc<StdMutex<Vec<HandlerProgress>>>,
) {
    let got: Arc<StdMutex<Vec<HandlerProgress>>> = Arc::default();
    let into = got.clone();
    let wait = ProgressWait {
        window: Duration::from_millis(window_ms),
        cap: Duration::from_millis(cap_ms),
        sink: Some(Arc::new(move |p| into.lock().unwrap().push(p))),
    };
    (Progresses::default(), wait, got)
}

#[test]
fn the_token_is_put_in_meta_beside_the_views_own_keys() {
    assert_eq!(
        with_token(json!({ "a": 1 }), 7),
        json!({ "a": 1, "_meta": { "progressToken": 7 } })
    );
    assert_eq!(
        with_token(
            json!({ "_meta": { "trace": 2, "progressToken": "forged" } }),
            7
        ),
        json!({ "_meta": { "trace": 2, "progressToken": 7 } })
    );
    assert_eq!(
        with_token(json!({ "_meta": "x" }), 7),
        json!({ "_meta": { "progressToken": 7 } })
    );
}

#[tokio::test(start_paused = true)]
async fn reports_keep_a_call_alive_past_its_window() {
    let (progresses, wait, got) = setup(300, 10_000);
    let (_registered, mut reports) = register(&progresses, 7);
    let (tx, mut rx) = oneshot::channel();
    let plugin = {
        let progresses = progresses.clone();
        tokio::spawn(async move {
            // 1.2 s of work, a report each 150 ms: four windows long.
            for n in 0..8 {
                tokio::time::sleep(Duration::from_millis(150)).await;
                deliver(&progresses, &report(f64::from(n)));
            }
            let _ = tx.send("done");
        })
    };
    let callers = Callers::default();
    let answer = answered_with_progress(&callers, 7, &mut rx, &mut reports, &wait).await;
    assert_eq!(answer.unwrap().unwrap(), "done");
    plugin.await.unwrap();
    let got = got.lock().unwrap();
    assert!(!got.is_empty() && got.len() <= 8, "{got:?}");
    assert_eq!(got[0].total, Some(10.0));
}

/// Runs `wait` once: its outcome, or none while it still waits.
async fn run_once<F: Future>(mut wait: Pin<&mut F>) -> Option<F::Output> {
    std::future::poll_fn(|cx| match wait.as_mut().poll(cx) {
        Poll::Ready(outcome) => Poll::Ready(Some(outcome)),
        Poll::Pending => Poll::Ready(None),
    })
    .await
}

/// A wait that runs late (its task held up past the window's end) sees that end and the report
/// delivered before it at once: the report broke the silence all the same.
#[tokio::test(start_paused = true)]
async fn a_report_delivered_within_the_window_counts_when_the_wait_runs_after_its_end() {
    let (progresses, wait, got) = setup(300, 10_000);
    let (_registered, mut reports) = register(&progresses, 7);
    let (tx, mut rx) = oneshot::channel();
    let callers = Callers::default();
    let waiting = answered_with_progress(&callers, 7, &mut rx, &mut reports, &wait);
    tokio::pin!(waiting);
    assert!(run_once(waiting.as_mut()).await.is_none(), "it waits");
    // Not run again until after the window's end, 1 ms after the report.
    tokio::time::advance(Duration::from_millis(299)).await;
    deliver(&progresses, &report(1.0));
    tokio::time::advance(Duration::from_millis(2)).await;
    let late = run_once(waiting.as_mut()).await;
    assert!(late.is_none(), "ended in spite of the report: {late:?}");
    assert_eq!(got.lock().unwrap().len(), 1, "the report reached the view");
    // The silence is counted from when the report was seen: a whole window more.
    tokio::time::advance(Duration::from_millis(299)).await;
    assert!(run_once(waiting.as_mut()).await.is_none(), "it still waits");
    tx.send("done").unwrap();
    assert_eq!(waiting.await.unwrap().unwrap(), "done");
}

#[tokio::test(start_paused = true)]
async fn a_call_that_stops_reporting_ends_a_window_after_its_last_report() {
    let (progresses, wait, _got) = setup(300, 10_000);
    let (_registered, mut reports) = register(&progresses, 7);
    let (_tx, mut rx) = oneshot::channel::<()>();
    let feeder = progresses.clone();
    tokio::spawn(async move {
        for n in 0..3 {
            tokio::time::sleep(Duration::from_millis(150)).await;
            deliver(&feeder, &report(f64::from(n)));
        }
    });
    let started = Instant::now();
    let callers = Callers::default();
    let ended = answered_with_progress(&callers, 7, &mut rx, &mut reports, &wait).await;
    assert_eq!(ended.unwrap_err(), Expired::Silent);
    // The last report came at about 450 ms; the window ran out 300 ms later.
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(700), "{took:?}");
    assert!(took < Duration::from_millis(2_000), "{took:?}");
}

#[tokio::test(start_paused = true)]
async fn the_cap_ends_a_call_however_much_it_reports() {
    let (progresses, wait, _got) = setup(300, 900);
    let (_registered, mut reports) = register(&progresses, 7);
    let (_tx, mut rx) = oneshot::channel::<()>();
    let feeder = progresses.clone();
    let plugin = tokio::spawn(async move {
        for n in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            deliver(&feeder, &report(f64::from(n)));
        }
    });
    let started = Instant::now();
    let callers = Callers::default();
    let ended = answered_with_progress(&callers, 7, &mut rx, &mut reports, &wait).await;
    assert_eq!(ended.unwrap_err(), Expired::Capped);
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(900), "{took:?}");
    assert!(took < Duration::from_millis(2_000), "{took:?}");
    plugin.abort();
}

#[tokio::test(start_paused = true)]
async fn a_flood_of_reports_reaches_the_view_four_a_second_the_newest_last() {
    let (progresses, wait, got) = setup(5_000, 10_000);
    let (_registered, mut reports) = register(&progresses, 7);
    let (tx, mut rx) = oneshot::channel();
    let feeder = progresses.clone();
    tokio::spawn(async move {
        for n in 0..=100 {
            deliver(&feeder, &report(f64::from(n)));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // Past one gap, so the newest waiting one goes out before the answer.
        tokio::time::sleep(PROGRESS_FORWARD_GAP * 2).await;
        let _ = tx.send(());
    });
    let started = Instant::now();
    let callers = Callers::default();
    answered_with_progress(&callers, 7, &mut rx, &mut reports, &wait)
        .await
        .unwrap()
        .unwrap();
    let got = got.lock().unwrap();
    let most = started.elapsed().as_millis() / PROGRESS_FORWARD_GAP.as_millis() + 1;
    assert!(got.len() as u128 <= most, "{} over {most}", got.len());
    assert_eq!(got.last().map(|p| p.progress), Some(100.0));
}

#[tokio::test(start_paused = true)]
async fn reports_for_a_token_nobody_waits_on_or_badly_made_are_ignored() {
    let (progresses, wait, got) = setup(300, 10_000);
    let (registered, mut reports) = register(&progresses, 7);
    deliver(&progresses, &json!({ "progressToken": 8, "progress": 1 }));
    deliver(&progresses, &json!({ "progressToken": 7, "progress": -1 }));
    deliver(&progresses, &json!({ "progressToken": "7", "progress": 1 }));
    assert!(!reports.has_changed().unwrap());
    drop(registered);
    assert!(lock(&progresses).is_empty(), "a finished call is forgotten");
    // Nothing is delivered after the end, so the call times out silent.
    deliver(&progresses, &report(1.0));
    let (_tx, mut rx) = oneshot::channel::<()>();
    let callers = Callers::default();
    let ended = answered_with_progress(&callers, 7, &mut rx, &mut reports, &wait).await;
    assert_eq!(ended.unwrap_err(), Expired::Silent);
    assert!(got.lock().unwrap().is_empty());
}
