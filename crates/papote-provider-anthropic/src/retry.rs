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
/// read: the API sends seconds). `None` when neither is there or readable.
pub fn asked_wait(headers: &HeaderMap) -> Option<Duration> {
    if let Some(ms) = header(headers, "retry-after-ms").and_then(|v| v.parse::<f64>().ok())
        && ms.is_finite()
        && ms >= 0.0
    {
        return Some(Duration::from_secs_f64((ms / 1000.0).min(86_400.0)));
    }
    header(headers, "retry-after")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| Duration::from_secs_f64(s.min(86_400.0)))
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

/// Whether a request that failed with `e` may be sent again: only when it never reached the
/// API (no connection, a connect timeout included). A read timeout waiting for the headers
/// comes after the request was sent; the API may be answering it, and a second one would be
/// billed too.
pub fn resend(e: &reqwest::Error) -> bool {
    e.is_connect()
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
}
