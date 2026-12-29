//! A repeating event's rule, kept on the event in the file as
//! `"repeat": { "every": "weekly", "interval": 2, "until": "2027-03-01" }` (or `"count": 10`
//! instead of `until`; `interval` 1 is left out), and the days it falls on. The event's own `date`
//! is the first occurrence. A monthly rule on the 31st skips the months that have no 31st, a yearly
//! one on 29 February the years that have none (as iCalendar does); `count` counts the days it
//! really falls on. The rule is read strictly: a key this version does not know refuses the file,
//! since guessing at a later rule would show the wrong days, and a file refused is never written.

use crate::event::{days_in_month, is_date};
use serde_json::{Map, Value, json};

/// The largest interval (every 99 weeks).
pub const MAX_INTERVAL: u64 = 99;
/// The most occurrences a `count` asks for.
pub const MAX_COUNT: u64 = 999;
/// The most occurrences of one event a listing expands, whatever its range.
pub const MAX_IN_RANGE: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Every {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Every {
    pub const NAMES: [&str; 4] = ["daily", "weekly", "monthly", "yearly"];

    fn of(name: &str) -> Option<Every> {
        Some(match name {
            "daily" => Every::Daily,
            "weekly" => Every::Weekly,
            "monthly" => Every::Monthly,
            "yearly" => Every::Yearly,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        Every::NAMES[self as usize]
    }
}

/// When the repeats stop.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    Never,
    /// The last day it may fall on, `YYYY-MM-DD`, included.
    Until(String),
    /// How many times it happens, the first included.
    Count(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Repeat {
    pub every: Every,
    /// 1 to [`MAX_INTERVAL`]: every `interval` days, weeks, months or years.
    pub interval: u64,
    pub end: End,
}

impl Repeat {
    /// Reads the rule of an event starting on `start` (a day already checked).
    pub fn read(value: &Value, start: &str) -> Result<Repeat, String> {
        let Some(m) = value.as_object() else {
            return Err("repeat must be an object such as {\"every\": \"weekly\"}".into());
        };
        if let Some(k) = m.keys().find(|k| !["every", "interval", "until", "count"].contains(&k.as_str())) {
            return Err(format!("repeat has a key {k} this version does not know"));
        }
        let every = m
            .get("every")
            .and_then(Value::as_str)
            .and_then(Every::of)
            .ok_or("repeat's every must be daily, weekly, monthly or yearly")?;
        let number = |key: &str, max: u64| -> Result<Option<u64>, String> {
            match m.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => match v.as_u64() {
                    Some(n) if (1..=max).contains(&n) => Ok(Some(n)),
                    _ => Err(format!("repeat's {key} must be a whole number from 1 to {max}")),
                },
            }
        };
        let interval = number("interval", MAX_INTERVAL)?.unwrap_or(1);
        let count = number("count", MAX_COUNT)?;
        let until = match m.get("until") {
            None | Some(Value::Null) => None,
            Some(Value::String(u)) if is_date(u) => Some(u.clone()),
            Some(_) => return Err("repeat's until must be a day written YYYY-MM-DD".into()),
        };
        let end = match (until, count) {
            (Some(_), Some(_)) => return Err("repeat takes until or count, not both".into()),
            (Some(u), None) if u.as_str() < start => return Err(format!("it repeats until {u}, before its first day {start}")),
            (Some(u), None) => End::Until(u),
            (None, Some(n)) => End::Count(n),
            (None, None) => End::Never,
        };
        Ok(Repeat { every, interval, end })
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("every".into(), json!(self.every.name()));
        if self.interval != 1 {
            m.insert("interval".into(), json!(self.interval));
        }
        match &self.end {
            End::Never => {}
            End::Until(u) => {
                m.insert("until".into(), json!(u));
            }
            End::Count(n) => {
                m.insert("count".into(), json!(n));
            }
        }
        Value::Object(m)
    }

    /// The days from `from` to `to` (both included) of an event first on `start`, but those of
    /// `except`; at most [`MAX_IN_RANGE`].
    pub fn days(&self, start: &str, from: &str, to: &str, except: &[String]) -> Vec<String> {
        let last = match &self.end {
            End::Until(u) if u.as_str() < to => u.as_str(),
            _ => to,
        };
        let mut out = Vec::new();
        let mut keep = |day: String| {
            if day.as_str() >= from && !except.contains(&day) {
                out.push(day);
            }
            out.len() < MAX_IN_RANGE
        };
        let count = match self.end {
            End::Count(n) => n,
            _ => u64::MAX,
        };
        let (y0, m0, d0) = parts(start);
        if matches!(self.every, Every::Daily | Every::Weekly) {
            let step = self.interval as i64 * if self.every == Every::Weekly { 7 } else { 1 };
            let first = serial(y0, m0, d0);
            let (fy, fm, fd) = parts(from);
            // Straight to the first step on or after `from`: every step is a real day.
            let skip = (serial(fy, fm, fd) - first).max(0);
            let mut k = (skip + step - 1) / step;
            // The end as a serial: a step past 9999-12-31 would be written with a five-digit year,
            // which compares below every day as text.
            let (ly, lm, ld) = parts(last);
            let last = serial(ly, lm, ld);
            while (k as u64) < count {
                let at = first + k * step;
                if at > last || !keep(format_day(at)) {
                    break;
                }
                k += 1;
            }
            return out;
        }
        let months = self.interval as i64 * if self.every == Every::Yearly { 12 } else { 1 };
        let (fy, fm, _) = parts(from);
        // Without a count, straight to the step of `from`'s month; with one, from the start, to
        // count the days skipped (at most `MAX_COUNT` found, so the walk is short).
        let mut i = if count == u64::MAX {
            ((fy - y0) * 12 + fm as i64 - m0 as i64).max(0) / months
        } else {
            0
        };
        let mut found = 0u64;
        while found < count {
            let index = (m0 as i64 - 1) + i * months;
            let (y, m) = (y0 + index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
            i += 1;
            if y > 9999 {
                break;
            }
            if d0 > days_in_month(y as u32, m) {
                continue;
            }
            found += 1;
            let day = format!("{y:04}-{m:02}-{d0:02}");
            if day.as_str() > last || !keep(day) {
                break;
            }
        }
        out
    }

    /// Whether an event first on `start` falls on `day`.
    pub fn falls_on(&self, start: &str, day: &str) -> bool {
        !self.days(start, day, day, &[]).is_empty()
    }

    /// The rule in words for the Assistant: `weekly`, `every 2 weeks until 2027-03-01`.
    pub fn describe(&self) -> String {
        let unit = ["day", "week", "month", "year"][self.every as usize];
        let mut text = if self.interval == 1 {
            self.every.name().to_owned()
        } else {
            format!("every {} {unit}s", self.interval)
        };
        match &self.end {
            End::Never => {}
            End::Until(u) => text.push_str(&format!(" until {u}")),
            End::Count(n) => text.push_str(&format!(", {n} times")),
        }
        text
    }
}

/// Year, month and day of a day already checked.
fn parts(day: &str) -> (i64, u32, u32) {
    let n = |r: std::ops::Range<usize>| day[r].parse::<u32>().unwrap_or(1);
    (i64::from(n(0..4)), n(5..7), n(8..10))
}

/// Days since 1970-01-01 (H. Hinnant's `days_from_civil`).
fn serial(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The day of a serial ([`serial`]'s inverse), `YYYY-MM-DD`.
fn format_day(z: i64) -> String {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
#[path = "repeat_tests.rs"]
mod tests;
