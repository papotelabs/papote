//! When a call that failed before its stream started is sent again, and after how long.
//!
//! The API says it in its answer: `retry-after` (seconds) or `retry-after-ms`, and
//! `x-should-retry`, which overrides the status (the official SDKs read the same headers).
//! Without them the wait doubles from the configured first one. A wait longer than
//! [`MAX_BACKOFF`] is not waited for: the error goes to the person with the wait, so the
//! turn-failed card can say when to try again.

use reqwest::header::HeaderMap;
use std::time::Duration;

/// The longest wait between two tries, whatever the API asks or the doubling reaches.
pub const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// The longest wait a `retry-after` is read as (a day), so a huge number does not overflow.
const MAX_ASKED: f64 = 86_400.0;

/// Whether a status is worth another try: a request timeout, a rate limit, overload
/// (`529`) and server errors.
pub fn retryable_status(status: u16) -> bool {
    matches!(status, 408 | 429 | 500 | 502 | 503 | 504 | 529)
}

/// Whether the answer with `status` and `headers` may be tried again: `x-should-retry` when
/// the API says, else the status.
pub fn should_retry(status: u16, headers: &HeaderMap) -> bool {
    match header(headers, "x-should-retry") {
        Some("true") => true,
        Some("false") => false,
        _ => retryable_status(status),
    }
}

/// The wait the API asked for: `retry-after-ms`, else `retry-after` in seconds (a date is not
/// read: the APIs send seconds). `None` when neither is there or readable.
pub fn asked_wait(headers: &HeaderMap) -> Option<Duration> {
    if let Some(ms) = header(headers, "retry-after-ms").and_then(|v| v.parse::<f64>().ok())
        && ms.is_finite()
        && ms >= 0.0
    {
        return Some(Duration::from_secs_f64((ms / 1000.0).min(MAX_ASKED)));
    }
    header(headers, "retry-after")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| Duration::from_secs_f64(s.min(MAX_ASKED)))
}

/// The wait in whole seconds, rounded up, for [`papote_core::provider::ProviderError`].
pub fn wait_seconds(wait: Duration) -> u32 {
    let secs = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
    u32::try_from(secs).unwrap_or(u32::MAX)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok().map(str::trim)
}

/// The wait before try number `attempt + 1` (`attempt` from 1): `first` doubled each time,
/// capped at [`MAX_BACKOFF`] so a large `max_retries` neither overflows nor waits for hours.
pub fn backoff(first: Duration, attempt: u32) -> Duration {
    let factor = 2u32
        .checked_pow(attempt.saturating_sub(1))
        .unwrap_or(u32::MAX);
    first
        .checked_mul(factor)
        .unwrap_or(MAX_BACKOFF)
        .min(MAX_BACKOFF)
}

/// Whether a request that failed with `e` may be sent again: when it never reached the API
/// (no connection, a connect timeout included), or any failure of an `idempotent` one (a
/// listing). A read timeout waiting for a chat completion's headers comes after the request
/// was sent; the API may be answering it, and a second one would be billed too.
pub fn resend(e: &reqwest::Error, idempotent: bool) -> bool {
    e.is_connect() || (idempotent && (e.is_timeout() || e.is_request()))
}

/// The wait before sending again a call answered with `status` and `headers`, `tried` tries
/// after the first having been made already; `None` when it is not to be sent again: the
/// status is not worth it, the `max_retries` are spent, or the wait (the one the API asked
/// for, else the doubling from `first`) is over [`MAX_BACKOFF`], which is the person's to take.
pub fn next_wait(
    status: u16,
    headers: &HeaderMap,
    tried: u32,
    max_retries: u32,
    first: Duration,
) -> Option<Duration> {
    if tried >= max_retries || !should_retry(status, headers) {
        return None;
    }
    let wait = asked_wait(headers).unwrap_or_else(|| backoff(first, tried.saturating_add(1)));
    (wait <= MAX_BACKOFF).then_some(wait)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_static(v));
        }
        h
    }

    #[test]
    fn the_backoff_doubles_then_stays_at_its_cap() {
        let first = Duration::from_millis(500);
        assert_eq!(backoff(first, 1), first);
        assert_eq!(backoff(first, 2), Duration::from_secs(1));
        assert_eq!(backoff(first, 8), MAX_BACKOFF);
        // 2^31 × 500 ms overflows a Duration product; 2^32 overflows the u32 power.
        assert_eq!(backoff(first, 33), MAX_BACKOFF);
        assert_eq!(backoff(first, u32::MAX), MAX_BACKOFF);
    }

    #[test]
    fn rate_limits_overload_and_server_errors_are_tried_again_unless_the_api_says_not() {
        let none = HeaderMap::new();
        for status in [408, 429, 500, 502, 503, 504, 529] {
            assert!(should_retry(status, &none), "{status}");
        }
        for status in [400, 401, 403, 404, 413] {
            assert!(!should_retry(status, &none), "{status}");
        }
        assert!(!should_retry(529, &headers(&[("x-should-retry", "false")])));
        assert!(should_retry(409, &headers(&[("x-should-retry", "true")])));
    }

    #[test]
    fn the_wait_asked_is_read_in_milliseconds_first_then_seconds() {
        assert_eq!(
            asked_wait(&headers(&[("retry-after", "30")])),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            asked_wait(&headers(&[
                ("retry-after-ms", "1500"),
                ("retry-after", "9")
            ])),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(asked_wait(&headers(&[("retry-after", "soon")])), None);
        assert_eq!(asked_wait(&headers(&[("retry-after", "-1")])), None);
        assert_eq!(asked_wait(&HeaderMap::new()), None);
        assert_eq!(wait_seconds(Duration::from_millis(1500)), 2);
        assert_eq!(wait_seconds(Duration::from_secs(30)), 30);
    }

    #[test]
    fn the_next_wait_follows_the_api_then_the_doubling_and_stops_at_the_cap() {
        let first = Duration::from_secs(1);
        let none = HeaderMap::new();
        // A rate limit with no word of when: the doubling.
        assert_eq!(next_wait(429, &none, 0, 2, first), Some(first));
        assert_eq!(
            next_wait(429, &none, 1, 2, first),
            Some(Duration::from_secs(2))
        );
        // The retries are spent, or the status is not worth one.
        assert_eq!(next_wait(429, &none, 2, 2, first), None);
        assert_eq!(next_wait(400, &none, 0, 2, first), None);
        // The wait asked for wins over the doubling, within the cap.
        let asked = headers(&[("retry-after", "7")]);
        assert_eq!(
            next_wait(429, &asked, 0, 2, first),
            Some(Duration::from_secs(7))
        );
        // Over the cap: the person takes it, with the wait on the error.
        let long = headers(&[("retry-after", "3600")]);
        assert_eq!(next_wait(429, &long, 0, 2, first), None);
        assert_eq!(next_wait(429, &none, u32::MAX, u32::MAX, first), None);
    }
}
