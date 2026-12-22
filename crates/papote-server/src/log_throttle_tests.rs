use super::*;
use crate::sessions::test_clock::TestClock;

fn throttle(clock: &TestClock) -> (LogThrottle, Arc<Mutex<Vec<String>>>) {
    let out: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = out.clone();
    let sink: Sink = Arc::new(move |line| sink.lock().unwrap().push(line.to_owned()));
    (LogThrottle::new(clock.now_fn(), LOG_GAP, sink), out)
}

#[test]
fn one_line_per_reason_per_period_and_the_next_says_how_many_were_left_out() {
    let clock = TestClock::new();
    let (log, out) = throttle(&clock);
    for i in 0..5 {
        log.log("bad host", || format!("bad host {i}"));
    }
    assert_eq!(*out.lock().unwrap(), ["bad host 0"]);
    // Just before the end of the period: still left out.
    clock.advance(LOG_GAP - Duration::from_millis(1));
    log.log("bad host", || "bad host 5".into());
    assert_eq!(out.lock().unwrap().len(), 1);
    // At its end the line is written, with the 5 left out (4 and the one just before).
    clock.advance(Duration::from_millis(1));
    log.log("bad host", || "bad host 6".into());
    let lines = out.lock().unwrap().clone();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[1],
        "bad host 6 (5 similar lines left out in the last 10s)"
    );
    // The count starts again: a lone line says nothing of the sort.
    clock.advance(LOG_GAP);
    log.log("bad host", || "bad host 7".into());
    assert_eq!(out.lock().unwrap()[2], "bad host 7");
}

#[test]
fn reasons_are_throttled_apart_and_a_left_out_line_is_never_built() {
    let clock = TestClock::new();
    let (log, out) = throttle(&clock);
    log.log("a", || "a1".into());
    log.log("b", || "b1".into());
    log.log("a", || panic!("built a line that is left out"));
    assert_eq!(*out.lock().unwrap(), ["a1", "b1"]);
    clock.advance(LOG_GAP);
    log.log("a", || "a2".into());
    log.log("b", || "b2".into());
    let lines = out.lock().unwrap().clone();
    assert_eq!(lines[2], "a2 (1 similar line left out in the last 10s)");
    assert_eq!(lines[3], "b2");
}
