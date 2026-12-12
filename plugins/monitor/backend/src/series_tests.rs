use super::*;

const DAY: u64 = 24 * 3600;
/// A start aligned on 10 minutes, so buckets are easy to count.
const T0: u64 = 1_800_000_000;

/// A series sampled every `every` seconds from `T0` for `span` seconds, memory = the time
/// offset, CPU 10 (or 50 on every tenth sample).
fn sampled(every: u64, span: u64) -> Series {
    let mut s = Series::default();
    let mut i = 0;
    let mut t = T0;
    while t < T0 + span {
        let cpu = if i % 10 == 9 { 50.0 } else { 10.0 };
        s.push(t, cpu, t - T0);
        s.prune(t, 7 * DAY);
        i += 1;
        t += every;
    }
    s
}

#[test]
fn ranges_parse_their_names_only() {
    for r in [Range::TenMinutes, Range::Hour, Range::Day] {
        assert_eq!(Range::parse(r.as_str()), Some(r));
    }
    assert_eq!(Range::parse("7d"), None);
}

#[test]
fn every_sample_is_kept_for_an_hour_and_no_longer() {
    let s = sampled(2, 2 * 3600);
    let now = T0 + 2 * 3600 - 2;
    let hour = s.points(Range::Hour, now);
    assert_eq!(hour.len(), 1801);
    assert!(hour.iter().all(|p| p.t >= now - 3600));
    assert_eq!(s.points(Range::TenMinutes, now).len(), 301);
    assert_eq!(s.raw.len(), 1801, "older samples are dropped");
}

#[test]
fn a_day_reads_minute_averages_with_their_peaks() {
    let s = sampled(2, 3 * 3600);
    let now = T0 + 3 * 3600 - 2;
    let day = s.points(Range::Day, now);
    // 180 minutes: 179 closed and the one being filled.
    assert_eq!(day.len(), 180);
    let first = day[0];
    assert_eq!(first.t, T0);
    // 30 samples a minute: memory 0, 2, …, 58 averages 29; CPU 10 with three 50s averages 14.
    assert_eq!(first.rss, 29);
    assert_eq!(first.rss_max, 58);
    assert!((first.cpu - 14.0).abs() < 1e-4, "{}", first.cpu);
    assert_eq!(first.cpu_max, 50.0);
}

#[test]
fn minute_averages_last_a_day_and_ten_minute_ones_the_retention() {
    let mut s = Series::default();
    // One sample a minute for 3 days.
    for m in 0..3 * 24 * 60 {
        let t = T0 + m * 60;
        s.push(t, 1.0, 1);
        s.prune(t, 2 * DAY);
    }
    let now = T0 + 3 * DAY - 60;
    assert!(s.minutes.points.iter().all(|p| p.t >= now - DAY));
    assert!(s.minutes.points.len() <= 24 * 60);
    let long = s.long_points();
    assert!(
        long.iter().all(|p| p.t >= now - 2 * DAY),
        "past the retention"
    );
    assert_eq!(long.len(), 2 * 24 * 6);
}

#[test]
fn a_series_that_stops_closes_its_buckets_then_empties() {
    let mut s = Series::default();
    s.push(T0, 5.0, 100);
    s.push(T0 + 2, 15.0, 300);
    assert_eq!(s.peaks(Range::Hour, T0 + 2), (300, 15.0));
    s.prune(T0 + 61, DAY);
    assert_eq!(s.minutes.points.len(), 1, "the minute is closed once over");
    assert_eq!(s.minutes.points[0].rss, 200);
    s.prune(T0 + 2 * DAY, DAY);
    assert!(s.is_empty());
    assert_eq!(s.len(), 0);
}

#[test]
fn peaks_cover_only_the_range() {
    let mut s = Series::default();
    s.push(T0, 90.0, 9_000);
    s.push(T0 + 1200, 1.0, 10);
    assert_eq!(s.peaks(Range::TenMinutes, T0 + 1200), (10, 1.0));
    assert_eq!(s.peaks(Range::Hour, T0 + 1200), (9_000, 90.0));
}

#[test]
fn a_week_at_two_seconds_stays_small() {
    // The wiki's "about 9 MB for 7 days" is for every series; one series is a few thousand points.
    let s = sampled(2, 7 * DAY);
    assert!(s.len() < 1800 + 1440 + 1010 + 4, "{}", s.len());
}
