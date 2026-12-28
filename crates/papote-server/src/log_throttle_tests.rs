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

fn client(n: u32) -> IpAddr {
    IpAddr::V4(std::net::Ipv4Addr::from(0xc000_0200 + n))
}

#[test]
fn one_clients_refusals_do_not_hide_another_clients() {
    let clock = TestClock::new();
    let (log, out) = throttle(&clock);
    for i in 0..5 {
        log.log_from("refused", client(1), || format!("refused one {i}"));
    }
    log.log_from("refused", client(2), || "refused two".into());
    assert_eq!(*out.lock().unwrap(), ["refused one 0", "refused two"]);
    clock.advance(LOG_GAP);
    log.log_from("refused", client(1), || "refused one again".into());
    let lines = out.lock().unwrap().clone();
    assert_eq!(
        lines[2],
        "refused one again (4 similar lines left out in the last 10s)"
    );
    // An IPv6 address is one client by its /64.
    log.log_from("v6", "2001:db8::1".parse().unwrap(), || "v6 a".into());
    log.log_from("v6", "2001:db8::2".parse().unwrap(), || "v6 b".into());
    assert_eq!(out.lock().unwrap().len(), 4);
}

#[test]
fn past_the_cap_the_idle_clients_go_and_else_the_reason_alone_throttles() {
    let clock = TestClock::new();
    let (log, out) = throttle(&clock);
    for n in 0..MAX_CLIENTS as u32 {
        log.log_from("refused", client(n), || format!("line {n}"));
    }
    assert_eq!(out.lock().unwrap().len(), MAX_CLIENTS);
    // All kept and all fresh: a client with no entry shares the reason's one line per period.
    log.log_from("refused", client(5000), || "first of the rest".into());
    log.log_from("refused", client(5001), || "second of the rest".into());
    let lines = out.lock().unwrap().clone();
    assert_eq!(lines.len(), MAX_CLIENTS + 1);
    assert_eq!(lines[MAX_CLIENTS], "first of the rest");
    // A client that has an entry is still throttled by it.
    log.log_from("refused", client(0), || panic!("built a line left out"));
    // Past the period the old ones are dropped and the table takes new clients again.
    clock.advance(LOG_GAP);
    log.log_from("refused", client(6000), || "a new client".into());
    log.log_from("refused", client(6001), || "another new client".into());
    let lines = out.lock().unwrap().clone();
    assert!(lines[MAX_CLIENTS + 1].starts_with("a new client"));
    assert_eq!(lines.len(), MAX_CLIENTS + 3);
    assert_eq!(log.slots.lock().unwrap().by_client.len(), 2);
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
