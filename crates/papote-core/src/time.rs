//! Time as the core sees it: milliseconds since the Unix epoch, read through [`Clock`], and
//! written or read as RFC 3339 text (the window console's times, its `since` filter).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Milliseconds since the Unix epoch (UTC). A `number` in TypeScript: it stays below 2^53.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Timestamp(#[ts(type = "number")] pub i64);

/// The current time. The core never reads the OS clock itself, so tests can fix it.
pub trait Clock: Send + Sync {
    /// Now.
    fn now(&self) -> Timestamp;
}

/// A future a [`Timer`] answers: ready once its duration has passed.
pub type Sleep = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

/// Waiting for a duration to pass. The core has no runtime, so a wait with a time limit (a
/// `papote.send_message` call waiting for its answer) asks the adapter for its timer; tests
/// give one they fire themselves.
pub trait Timer: Send + Sync {
    /// A future ready once `duration` has passed. Dropping it cancels the wait.
    fn sleep(&self, duration: std::time::Duration) -> Sleep;
}

/// `ms` since the Unix epoch as an RFC 3339 UTC time with milliseconds.
pub fn format_rfc3339(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let in_day = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1000 % 60,
        in_day % 1000
    )
}

/// `ms` since the Unix epoch as a date and a time of day on a clock `offset_seconds` east of
/// UTC, for a text the person reads: `13 Dec 07:30`.
pub fn format_day_time(ms: i64, offset_seconds: i32) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let wall = ms.saturating_add(i64::from(offset_seconds) * 1000);
    let in_day = wall.rem_euclid(86_400_000);
    let (_, m, d) = civil_from_days(wall.div_euclid(86_400_000));
    let month = usize::try_from(m - 1)
        .ok()
        .and_then(|i| MONTHS.get(i))
        .copied()
        .unwrap_or("?");
    format!(
        "{d} {month} {:02}:{:02}",
        in_day / 3_600_000,
        in_day / 60_000 % 60
    )
}

/// The year, month and day of `days` since 1970-01-01 (proleptic Gregorian).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Days since 1970-01-01 of a civil date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// An RFC 3339 time (`2026-01-31T12:00:00Z`, `…12:00:00.5+02:00`) as milliseconds since the
/// Unix epoch; `None` when it is not one.
pub fn parse_rfc3339(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    let num = |from: usize, len: usize| digits_at(b, from, len);
    let at = |i: usize| b.get(i).copied();
    let (y, mo, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    if at(4)? != b'-' || at(7)? != b'-' || !matches!(at(10)?, b'T' | b't' | b' ') {
        return None;
    }
    let (h, mi, s) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    if at(13)? != b':' || at(16)? != b':' {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month_days = match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=month_days).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let (millis, i) = fraction_millis(b, 19)?;
    let offset = utc_offset_minutes(b, i)?;
    let secs = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s - offset * 60;
    Some(secs * 1000 + millis)
}

/// The `len` ASCII digits of `b` from `from` as a number; `None` when short or not all digits.
fn digits_at(b: &[u8], from: usize, len: usize) -> Option<i64> {
    let digits = b.get(from..from + len)?;
    digits
        .iter()
        .all(u8::is_ascii_digit)
        .then(|| digits.iter().fold(0, |n, d| n * 10 + i64::from(d - b'0')))
}

/// The optional `.fraction` of seconds at `at`, as milliseconds (further digits dropped), and
/// the index just past it; `None` when a `.` has no digit after it.
fn fraction_millis(b: &[u8], at: usize) -> Option<(i64, usize)> {
    if b.get(at) != Some(&b'.') {
        return Some((0, at));
    }
    let start = at + 1;
    let len = b[start..].iter().take_while(|c| c.is_ascii_digit()).count();
    if len == 0 {
        return None;
    }
    let millis = b[start..start + len]
        .iter()
        .take(3)
        .enumerate()
        .map(|(k, c)| i64::from(c - b'0') * 10_i64.pow(2 - k as u32))
        .sum();
    Some((millis, start + len))
}

/// The UTC offset in minutes of the `Z` or `±hh:mm` that must end `b` from index `i`.
fn utc_offset_minutes(b: &[u8], i: usize) -> Option<i64> {
    match *b.get(i)? {
        b'Z' | b'z' if i + 1 == b.len() => Some(0),
        sign @ (b'+' | b'-') if i + 6 == b.len() && b.get(i + 3) == Some(&b':') => {
            let (oh, om) = (digits_at(b, i + 1, 2)?, digits_at(b, i + 4, 2)?);
            if oh > 23 || om > 59 {
                return None;
            }
            let minutes = oh * 60 + om;
            Some(if sign == b'+' { minutes } else { -minutes })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_and_time_are_written_on_the_local_clock() {
        // 2027-01-15T08:00:00Z.
        assert_eq!(format_day_time(1_800_000_000_123, 0), "15 Jan 08:00");
        assert_eq!(format_day_time(1_800_000_000_123, 3600), "15 Jan 09:00");
        // Past midnight on a clock east of UTC, before it on one west.
        assert_eq!(
            format_day_time(1_800_000_000_123, 16 * 3600),
            "16 Jan 00:00"
        );
        assert_eq!(
            format_day_time(1_800_000_000_123, -9 * 3600),
            "14 Jan 23:00"
        );
    }

    #[test]
    fn times_round_trip_through_rfc3339() {
        assert_eq!(format_rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format_rfc3339(1_800_000_000_123),
            "2027-01-15T08:00:00.123Z"
        );
        assert_eq!(format_rfc3339(-1), "1969-12-31T23:59:59.999Z");
        for ms in [0, 951_782_400_000, 1_709_208_000_999, 1_800_000_000_123] {
            assert_eq!(parse_rfc3339(&format_rfc3339(ms)), Some(ms), "{ms}");
        }
        assert_eq!(
            parse_rfc3339("2026-01-31T12:00:00+02:00"),
            parse_rfc3339("2026-01-31T10:00:00Z")
        );
        assert_eq!(
            parse_rfc3339("2026-01-31T12:00:00.5z"),
            parse_rfc3339("2026-01-31T12:00:00Z").map(|t| t + 500)
        );
        for bad in [
            "",
            "2026-01-31",
            "2026-02-30T00:00:00Z",
            "2026-01-31T24:00:00Z",
            "2026-01-31T00:00:00",
            "2026-01-31T00:00:00+0200",
            "yesterday",
            "2026-01-31T00:00:00.Z",
        ] {
            assert_eq!(parse_rfc3339(bad), None, "{bad}");
        }
    }
}
