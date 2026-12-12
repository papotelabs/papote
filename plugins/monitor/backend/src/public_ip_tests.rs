use super::*;
use std::collections::HashMap;

const T0: u64 = 1_800_000_000;
const HOUR: u64 = 3600;
const IP: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 7);

/// Runs the lookup as the thread does, a minute at a time from `T0` for `minutes`, with `fake`
/// answering each request; returns the times of the requests.
fn drive(
    lookup: &mut Lookup,
    on: bool,
    refresh: u64,
    minutes: u64,
    mut fake: impl FnMut(u64) -> Result<Ipv4Addr, String>,
) -> Vec<u64> {
    let mut asked = Vec::new();
    for m in 0..=minutes {
        let now = T0 + m * 60;
        if lookup.next(on, refresh).is_some_and(|due| now >= due) {
            asked.push(now);
            lookup.record(fake(now), now);
        }
    }
    asked
}

#[test]
fn off_makes_no_request_and_says_off() {
    let mut l = Lookup::default();
    assert_eq!(l.next(false, HOUR), None);
    assert!(drive(&mut l, false, HOUR, 600, |_| panic!("no request when off")).is_empty());
    assert_eq!(l.report(false), json!({ "state": "off" }));
}

#[test]
fn on_looks_up_at_start_then_every_refresh() {
    let mut l = Lookup::default();
    assert_eq!(l.next(true, HOUR), Some(0), "at start");
    assert_eq!(l.report(true), json!({ "state": "on" }));
    let asked = drive(&mut l, true, HOUR, 180, |_| Ok(IP));
    assert_eq!(asked, [T0, T0 + HOUR, T0 + 2 * HOUR, T0 + 3 * HOUR]);
    assert_eq!(
        l.report(true),
        json!({ "state": "on", "address": "203.0.113.7", "checkedAt": T0 + 3 * HOUR, "lastGoodAt": T0 + 3 * HOUR })
    );
}

#[test]
fn a_failure_keeps_the_last_good_value_and_says_unavailable() {
    let mut l = Lookup::default();
    l.record(Ok(IP), T0);
    l.record(Err("timed out".into()), T0 + HOUR);
    assert_eq!(
        l.report(true),
        json!({ "state": "unavailable", "address": "203.0.113.7", "lastGoodAt": T0, "checkedAt": T0 + HOUR, "error": "timed out" })
    );
    let mut never = Lookup::default();
    never.record(Err("refused".into()), T0);
    assert_eq!(
        never.report(true),
        json!({ "state": "unavailable", "checkedAt": T0, "error": "refused" })
    );
}

#[test]
fn failures_back_off_doubling_up_to_the_refresh() {
    let mut l = Lookup::default();
    let asked = drive(&mut l, true, 30 * 60, 120, |_| Err("down".into()));
    let gaps: Vec<u64> = asked.windows(2).map(|w| (w[1] - w[0]) / 60).collect();
    assert_eq!(gaps, [1, 2, 4, 8, 16, 30, 30], "minutes between requests");
}

#[test]
fn a_success_ends_the_backoff() {
    let mut l = Lookup::default();
    let mut answers = vec![Err("down".to_string()), Err("down".into()), Ok(IP)].into_iter();
    let asked = drive(&mut l, true, HOUR, 100, |_| {
        answers.next().unwrap_or(Ok(IP))
    });
    assert_eq!(asked, [T0, T0 + 60, T0 + 180, T0 + 180 + HOUR]);
    assert_eq!(l.report(true)["state"], "on");
}

#[test]
fn a_shorter_refresh_takes_effect_at_once() {
    let mut l = Lookup::default();
    l.record(Ok(IP), T0);
    assert_eq!(l.next(true, 360 * 60), Some(T0 + 6 * HOUR));
    assert_eq!(l.next(true, 10 * 60), Some(T0 + 600));
}

#[test]
fn turning_it_back_on_waits_out_the_interval() {
    let mut l = Lookup::default();
    l.record(Ok(IP), T0);
    assert_eq!(l.next(false, HOUR), None);
    assert_eq!(l.next(true, HOUR), Some(T0 + HOUR));
}

#[test]
fn the_answer_is_one_ipv4_address() {
    assert_eq!(parse_answer("203.0.113.7"), Ok(IP));
    assert_eq!(parse_answer("  203.0.113.7\r\n"), Ok(IP));
    for bad in [
        "",
        "2001:db8::1",
        "203.0.113",
        "203.0.113.7.1",
        "203.0.113.256",
        "203.0.113.07",
        "203.0.113.7 extra",
        "<html>blocked</html>",
        "{\"ip\":\"203.0.113.7\"}",
        "0.0.0.0",
        "127.0.0.1",
        "255.255.255.255",
        "224.0.0.1",
    ] {
        assert!(parse_answer(bad).is_err(), "{bad:?} was taken");
    }
}

#[test]
fn a_long_bad_answer_is_clipped_in_the_error() {
    let why = parse_answer(&"x".repeat(500)).unwrap_err();
    assert!(why.len() < 100, "{why}");
}

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    move |k| map.get(k).cloned()
}

#[test]
fn the_proxy_comes_from_https_proxy_then_http_proxy() {
    let papote = "http://papote:ab12@127.0.0.1:50123";
    assert_eq!(
        proxy_url(env(&[
            ("HTTPS_PROXY", papote),
            ("HTTP_PROXY", "http://other:1")
        ])),
        Some(papote.into())
    );
    assert_eq!(
        proxy_url(env(&[("HTTP_PROXY", papote)])),
        Some(papote.into())
    );
    assert_eq!(
        proxy_url(env(&[("https_proxy", papote)])),
        Some(papote.into())
    );
    assert_eq!(
        proxy_url(env(&[("HTTPS_PROXY", "HTTP://PAPOTE:AB@127.0.0.1:1")])),
        Some("HTTP://PAPOTE:AB@127.0.0.1:1".into()),
        "the scheme without letter case"
    );
}

#[test]
fn without_a_usable_proxy_it_connects_directly() {
    assert_eq!(proxy_url(env(&[])), None);
    assert_eq!(proxy_url(env(&[("HTTPS_PROXY", "  ")])), None);
    assert_eq!(
        proxy_url(env(&[("ALL_PROXY", "socks5h://papote:x@127.0.0.1:1")])),
        None,
        "ALL_PROXY is SOCKS: not read"
    );
    assert_eq!(
        proxy_url(env(&[("HTTPS_PROXY", "socks5://127.0.0.1:1")])),
        None
    );
    assert_eq!(proxy_url(env(&[("HTTPS_PROXY", "http://")])), None);
}

#[test]
fn errors_never_show_the_credential() {
    let why = "proxy http://papote:secret123@127.0.0.1:9 refused";
    assert_eq!(
        scrub(why, Some("secret123")),
        "proxy http://papote:***@127.0.0.1:9 refused"
    );
    assert_eq!(scrub(why, None), why);
    assert_eq!(scrub(why, Some("")), why);
}
