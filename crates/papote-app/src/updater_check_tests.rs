//! Tests of a check that hangs, panics or fails (the machine must leave `checking`, and a later
//! check go ahead), and of the `seq` that orders statuses. No network: the fetch is given, or
//! is the real one, which panics on the mock app's missing updater plugin.

use super::*;
use crate::check_limit::{PANICKED, TIMED_OUT};
use tauri::Listener;

type Fetched = Result<Option<(Update, Offered)>, String>;

/// The `update-status` events the app sends, as JSON, in the order they arrive.
fn events(app: &tauri::App<MockRuntime>) -> Arc<Mutex<Vec<serde_json::Value>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    app.listen_any(EVENT, move |e| {
        if let Ok(v) = serde_json::from_str(e.payload()) {
            sink.lock().unwrap().push(v);
        }
    });
    seen
}

fn error_of(s: &UpdateStatus) -> &str {
    match &s.state {
        UpdateState::Error { message } => message,
        other => panic!("expected an error, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_check_that_never_answers_times_out_into_an_error() {
    let dir = Dir::new("hang");
    let u = configured(&dir);
    let app = app();
    let hang = |_| std::future::pending::<Fetched>();
    let status = u.check_with(app.handle(), CHECK_TIMEOUT, hang).await;
    assert_eq!(error_of(&status), TIMED_OUT);
    assert_eq!(status.last_checked, None);

    let answered = |_| async { Fetched::Ok(None) };
    let again = u.check_with(app.handle(), CHECK_TIMEOUT, answered).await;
    assert_eq!(again.state, UpdateState::Idle, "a later check was skipped");
    assert!(again.last_checked.is_some());
}

#[tokio::test]
async fn a_panic_in_the_fetch_leaves_an_error_not_checking() {
    let dir = Dir::new("panic");
    let u = configured(&dir);
    let app = app();
    let boom = |_| async { panic!("inside the updater") };
    let status = u
        .check_with::<_, _, _>(app.handle(), CHECK_TIMEOUT, boom)
        .await;
    assert_eq!(error_of(&status), PANICKED);

    let sync_boom = |_| -> std::future::Ready<Fetched> { panic!("before the future") };
    let status = u.check_with(app.handle(), CHECK_TIMEOUT, sync_boom).await;
    assert_eq!(error_of(&status), PANICKED, "a later check was skipped");
}

#[tokio::test]
async fn the_real_fetch_panicking_on_the_mock_app_leaves_an_error() {
    let dir = Dir::new("panic-real");
    let u = configured(&dir);
    let status = u.check(app().handle()).await;
    assert_eq!(error_of(&status), PANICKED);
    assert_eq!(u.lock().machine.start_check(), CheckStart::Go);
}

#[tokio::test]
async fn a_failed_fetch_is_an_error_and_allows_a_later_check() {
    let dir = Dir::new("fail");
    let u = configured(&dir);
    let app = app();
    let refused =
        |_| async { Fetched::Err("The update feed offered Papote 0.0.1: refused.".into()) };
    let status = u.check_with(app.handle(), CHECK_TIMEOUT, refused).await;
    assert!(error_of(&status).contains("refused"));
    assert!(u.lock().offered.is_none(), "a refused offer was kept");
    assert_eq!(u.lock().machine.start_check(), CheckStart::Go);
}

#[test]
fn statuses_carry_strictly_increasing_seq() {
    let dir = Dir::new("seq");
    let u = configured(&dir);
    let app = app();
    let first = u.status();
    assert!(first.seq >= 1);
    let second = u.status();
    put(&u, Stage::Downloading);
    u.lock().download = Some(pending_download().0);
    let third = u.cancel(app.handle());
    assert!(first.seq < second.seq && second.seq < third.seq);
}

#[test]
fn concurrent_statuses_never_share_a_seq() {
    let dir = Dir::new("seq-race");
    let u = configured(&dir);
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let u = u.clone();
            std::thread::spawn(move || (0..200).map(|_| u.status().seq).collect::<Vec<_>>())
        })
        .collect();
    let mut all: Vec<u64> = threads
        .into_iter()
        .flat_map(|t| t.join().unwrap())
        .collect();
    let n = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), n, "two statuses shared a seq");
}

#[tokio::test]
async fn a_late_progress_status_orders_before_the_cancel() {
    let dir = Dir::new("seq-late");
    let u = configured(&dir);
    let app = app();
    put(&u, Stage::Downloading);
    u.lock().download = Some(pending_download().0);
    // What the download thread built under the lock, and sends after releasing it.
    let progress = {
        let mut inner = u.lock();
        inner.machine.progress(10, Some(100));
        u.next_status(&mut inner)
    };
    let cancelled = u.cancel(app.handle());
    assert!(
        u.lock().download.is_none(),
        "the download was not cancelled"
    );
    assert!(
        progress.seq < cancelled.seq,
        "the shell could not drop the late progress"
    );
}

#[tokio::test]
async fn the_answer_and_the_event_of_one_change_agree() {
    let dir = Dir::new("seq-agree");
    let u = configured(&dir);
    let app = app();
    let seen = events(&app);

    put(&u, Stage::Downloading);
    u.lock().download = Some(pending_download().0);
    let answered = u.cancel(app.handle());
    let last = seen.lock().unwrap().last().cloned();
    assert_eq!(last, Some(serde_json::to_value(&answered).unwrap()));

    // The download is gone; a failed one leaves an error, from which a check starts over.
    u.lock().machine.failed("offline".into());
    let fetch = |_| async { Fetched::Ok(None) };
    let answered = u.check_with(app.handle(), CHECK_TIMEOUT, fetch).await;
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen.last(),
        Some(&serde_json::to_value(&answered).unwrap()),
        "the check answered another status than the one it sent"
    );
    let seqs: Vec<u64> = seen.iter().filter_map(|v| v["seq"].as_u64()).collect();
    assert!(
        seqs.windows(2).all(|w| w[0] < w[1]),
        "events out of order: {seqs:?}"
    );
    assert_eq!(seen[seen.len() - 2]["state"]["kind"], "checking");
}
