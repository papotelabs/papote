//! One measured line over time (a process, a kind, the total), kept at three resolutions as
//! the wiki's averaging says: every sample for 1 hour, a minute's average for 24 hours, then
//! 10 minutes' averages up to `retentionDays`. Each averaged point keeps its peaks too, so a
//! range's peak survives the averaging.

use std::collections::VecDeque;

/// Every sample is kept this long (seconds).
pub const RAW_SPAN: u64 = 3600;
/// Minute averages are kept this long.
pub const MINUTE_SPAN: u64 = 24 * 3600;
const MINUTE: u64 = 60;
const TEN_MINUTES: u64 = 600;

/// A point: a sample, or the average of a bucket starting at `t`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Seconds since the Unix epoch: the sample's time, or its bucket's start.
    pub t: u64,
    /// CPU, percent of the whole computer.
    pub cpu: f32,
    /// Resident memory, bytes.
    pub rss: u64,
    /// The highest CPU sampled in the bucket (`cpu` for a sample).
    pub cpu_max: f32,
    /// The highest memory sampled in the bucket (`rss` for a sample).
    pub rss_max: u64,
}

/// The span a history query covers, as the tab's Range switch and the tool name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    TenMinutes,
    Hour,
    Day,
}

impl Range {
    /// `10m`, `1h` or `24h`.
    pub fn parse(text: &str) -> Option<Range> {
        match text {
            "10m" => Some(Range::TenMinutes),
            "1h" => Some(Range::Hour),
            "24h" => Some(Range::Day),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Range::TenMinutes => "10m",
            Range::Hour => "1h",
            Range::Day => "24h",
        }
    }

    /// Its length in seconds.
    pub fn seconds(self) -> u64 {
        match self {
            Range::TenMinutes => 600,
            Range::Hour => RAW_SPAN,
            Range::Day => MINUTE_SPAN,
        }
    }

    /// Whether it reads samples (else minute averages).
    fn raw(self) -> bool {
        self.seconds() <= RAW_SPAN
    }
}

/// The samples of one bucket being averaged.
#[derive(Debug, Clone, Copy)]
struct Bucket {
    start: u64,
    n: u32,
    cpu_sum: f64,
    rss_sum: u128,
    cpu_max: f32,
    rss_max: u64,
}

impl Bucket {
    fn new(start: u64) -> Bucket {
        Bucket {
            start,
            n: 0,
            cpu_sum: 0.0,
            rss_sum: 0,
            cpu_max: 0.0,
            rss_max: 0,
        }
    }

    fn add(&mut self, cpu: f32, rss: u64) {
        self.n += 1;
        self.cpu_sum += f64::from(cpu);
        self.rss_sum += u128::from(rss);
        self.cpu_max = self.cpu_max.max(cpu);
        self.rss_max = self.rss_max.max(rss);
    }

    fn point(&self) -> Point {
        let n = self.n.max(1);
        Point {
            t: self.start,
            cpu: (self.cpu_sum / f64::from(n)) as f32,
            rss: u64::try_from(self.rss_sum / u128::from(n)).unwrap_or(u64::MAX),
            cpu_max: self.cpu_max,
            rss_max: self.rss_max,
        }
    }
}

/// One tier: closed buckets of `width` seconds and the bucket being filled.
#[derive(Debug, Clone)]
struct Tier {
    width: u64,
    points: VecDeque<Point>,
    open: Option<Bucket>,
}

impl Tier {
    fn new(width: u64) -> Tier {
        Tier {
            width,
            points: VecDeque::new(),
            open: None,
        }
    }

    fn add(&mut self, t: u64, cpu: f32, rss: u64) {
        let start = t - t % self.width;
        if self.open.is_some_and(|b| b.start != start) {
            self.close();
        }
        self.open
            .get_or_insert_with(|| Bucket::new(start))
            .add(cpu, rss);
    }

    fn close(&mut self) {
        if let Some(bucket) = self.open.take() {
            self.points.push_back(bucket.point());
        }
    }

    /// Closes a bucket whose time is over and drops points that started before `keep_from`.
    fn prune(&mut self, now: u64, keep_from: u64) {
        if self.open.is_some_and(|b| b.start + self.width <= now) {
            self.close();
        }
        while self.points.front().is_some_and(|p| p.t < keep_from) {
            self.points.pop_front();
        }
    }

    /// Closed points from `from` on, then the open bucket's average so far.
    fn since(&self, from: u64) -> impl Iterator<Item = Point> + '_ {
        let open = self.open.filter(|b| b.start >= from).map(|b| b.point());
        self.points
            .iter()
            .filter(move |p| p.t >= from)
            .copied()
            .chain(open)
    }

    fn is_empty(&self) -> bool {
        self.points.is_empty() && self.open.is_none()
    }
}

/// A measured line at its three resolutions.
#[derive(Debug, Clone)]
pub struct Series {
    raw: VecDeque<Point>,
    minutes: Tier,
    tens: Tier,
}

impl Default for Series {
    fn default() -> Self {
        Series {
            raw: VecDeque::new(),
            minutes: Tier::new(MINUTE),
            tens: Tier::new(TEN_MINUTES),
        }
    }
}

impl Series {
    /// Adds a sample taken at `t`. Samples come in time order.
    pub fn push(&mut self, t: u64, cpu: f32, rss: u64) {
        self.raw.push_back(Point {
            t,
            cpu,
            rss,
            cpu_max: cpu,
            rss_max: rss,
        });
        self.minutes.add(t, cpu, rss);
        self.tens.add(t, cpu, rss);
    }

    /// Drops what is older than each tier keeps at `now`, 10-minute averages past `retention`
    /// seconds, and closes the buckets whose time is over.
    pub fn prune(&mut self, now: u64, retention: u64) {
        let from = |span: u64| now.saturating_sub(span);
        while self.raw.front().is_some_and(|p| p.t < from(RAW_SPAN)) {
            self.raw.pop_front();
        }
        self.minutes.prune(now, from(MINUTE_SPAN.min(retention)));
        self.tens.prune(now, from(retention));
    }

    /// The points of `range` ending at `now`: samples up to an hour, minute averages for 24 h.
    pub fn points(&self, range: Range, now: u64) -> Vec<Point> {
        let from = now.saturating_sub(range.seconds());
        if range.raw() {
            self.raw.iter().filter(|p| p.t >= from).copied().collect()
        } else {
            self.minutes.since(from).collect()
        }
    }

    /// The 10-minute averages kept: no Range reads past 24 h yet, so only the tests do.
    #[cfg(test)]
    pub fn long_points(&self) -> Vec<Point> {
        self.tens.since(0).collect()
    }

    /// The highest memory and CPU of `range` ending at `now` (0 when nothing was sampled).
    pub fn peaks(&self, range: Range, now: u64) -> (u64, f32) {
        self.points(range, now)
            .iter()
            .fold((0, 0.0), |(rss, cpu), p| {
                (rss.max(p.rss_max), cpu.max(p.cpu_max))
            })
    }

    /// The latest sample, if any is still kept.
    #[cfg(test)]
    pub fn last(&self) -> Option<Point> {
        self.raw.back().copied()
    }

    /// Whether nothing is left at any resolution.
    pub fn is_empty(&self) -> bool {
        self.raw.is_empty() && self.minutes.is_empty() && self.tens.is_empty()
    }

    /// How many points it holds, all resolutions together.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        let open = |t: &Tier| usize::from(t.open.is_some());
        self.raw.len()
            + self.minutes.points.len()
            + open(&self.minutes)
            + self.tens.points.len()
            + open(&self.tens)
    }
}

#[cfg(test)]
#[path = "series_tests.rs"]
mod tests;
