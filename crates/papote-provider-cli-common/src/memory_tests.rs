use super::*;
use std::sync::Mutex;

const CAP: u64 = 4096 * MIB;
const EVERY: Duration = Duration::from_millis(1);

/// Readings taken in turn, the last one repeated.
fn readings_of(values: &[u64]) -> impl Fn() -> Result<u64, ProcessError> + use<> {
    let values = values.to_vec();
    let next = Mutex::new(0usize);
    move || {
        let mut at = next.lock().unwrap();
        let used = values[(*at).min(values.len() - 1)];
        *at += 1;
        Ok(used)
    }
}

#[tokio::test]
async fn the_watch_reports_the_first_reading_over_the_cap_once() {
    let (tx, mut rx) = mpsc::channel(4);
    let readings = Arc::new(Readings::default());
    let reads = readings_of(&[100 * MIB, CAP, CAP + MIB, 9000 * MIB]);
    watch(reads, CAP, EVERY, readings.clone(), tx, |used| used).await;
    assert_eq!(rx.recv().await, Some(CAP + MIB));
    assert!(rx.recv().await.is_none(), "one report, then the watch ends");
    assert_eq!(readings.highest().load(Ordering::Relaxed), CAP + MIB);
    assert_eq!(readings.over().load(Ordering::SeqCst), CAP + MIB);
}

#[tokio::test]
async fn a_full_channel_cannot_hold_the_report_back() {
    let (tx, _rx) = mpsc::channel(1);
    tx.try_send(0).unwrap();
    let readings = Arc::new(Readings::default());
    let reads = readings_of(&[CAP + MIB]);
    watch(reads, CAP, EVERY, readings.clone(), tx, |used| used).await;
    assert_eq!(readings.over().load(Ordering::SeqCst), CAP + MIB);
}

#[tokio::test]
async fn a_failed_reading_is_skipped() {
    let (tx, mut rx) = mpsc::channel(4);
    let readings = Arc::new(Readings::default());
    let calls = Mutex::new(0usize);
    let reads = move || {
        let mut calls = calls.lock().unwrap();
        *calls += 1;
        if *calls < 3 {
            Err(ProcessError::Io(std::io::Error::other("no reading")))
        } else {
            Ok(CAP + MIB)
        }
    };
    watch(reads, CAP, EVERY, readings, tx, |used| used).await;
    assert_eq!(rx.recv().await, Some(CAP + MIB));
}

#[test]
fn the_failure_names_the_cli_and_the_cap() {
    let failure = over_cap("Codex CLI", CAP);
    assert_eq!(failure.kind, ProviderErrorKind::Other);
    assert!(
        failure
            .message
            .starts_with("Codex CLI's processes used more than 4096 MB")
    );
    assert!(failure.message.ends_with("the turn failed"));
    let ending = over_cap_ending("X", CAP, "the compaction failed");
    assert!(ending.message.ends_with("the compaction failed"));
}

#[test]
fn a_peak_within_a_tenth_of_the_cap_counts_as_reaching_it() {
    assert!(near(CAP, CAP));
    assert!(near(CAP - CAP / 10, CAP));
    assert!(!near(CAP - CAP / 10 - 1, CAP));
}
