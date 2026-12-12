//! The four alerts (wiki: Monitor plugin › Settings and alerts), evaluated from the samples and
//! the disk measurements, with no clock or I/O of their own so they are tested with made-up
//! series:
//!
//! - **memory:** the counted processes' resident memory above `memoryAlertPercent` of the
//!   computer's for `memoryAlertMinutes`; culprit, the biggest of them now.
//! - **cpu:** their CPU above `cpuAlertPercent` of the computer for `cpuAlertMinutes`; culprit,
//!   the one that used the most CPU since the crossing (its CPU-seconds: each sample weighted by
//!   the seconds since the one before, so a moment's spike of another does not take the blame,
//!   nor does the pace, which changes when a view opens).
//! - **disk:** the data folder's drive with less than `diskAlertFreeGb` free, after each
//!   measurement; no culprit.
//! - **process:** one counted process above `processAlertGb` (off by default); culprit, the
//!   biggest such process.
//!
//! **No flapping.** An alert starts once its bar is crossed for its minutes (the process and disk
//! alerts at once). It clears only once its value is under the bar less [`HYSTERESIS`] for
//! [`CLEAR_AFTER`] (disk: on one measurement, which come 10 minutes apart). A start tells the
//! person (a notice, when `notify` is on) only when the alert had stayed clear for [`REARM`]
//! before it: "once per crossing; again only after it cleared for 5 min".

use crate::config::AlertSettings;
use crate::history::{Key, Proc, Snapshot};
use crate::kind::Kind;
use std::collections::{HashMap, VecDeque};

/// How long a value stays under the bar before an alert clears, seconds.
pub const CLEAR_AFTER: u64 = 60;
/// How far under the bar a value must go to count as under: 5% of the bar.
pub const HYSTERESIS: f64 = 0.05;
/// How long an alert must have been clear for its next start to notify again, seconds.
pub const REARM: u64 = 5 * 60;
/// Events kept: the last day's, at most this many.
pub const MAX_EVENTS: usize = 100;
const EVENTS_SPAN: u64 = 24 * 3600;

/// Which alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AlertId {
    Memory,
    Process,
    Cpu,
    Disk,
}

impl AlertId {
    /// In the order the status item picks the one it shows: memory first.
    pub const ALL: [AlertId; 4] = [
        AlertId::Memory,
        AlertId::Process,
        AlertId::Cpu,
        AlertId::Disk,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AlertId::Memory => "memory",
            AlertId::Process => "process",
            AlertId::Cpu => "cpu",
            AlertId::Disk => "disk",
        }
    }
}

/// The process an alert names.
#[derive(Debug, Clone, PartialEq)]
pub struct Culprit {
    pub pid: u32,
    pub started_at: u64,
    pub name: String,
    pub kind: Kind,
    /// Its memory and CPU in the last sample.
    pub rss: u64,
    pub cpu: f32,
}

impl Culprit {
    fn of(p: &Proc) -> Culprit {
        Culprit {
            pid: p.pid,
            started_at: p.start,
            name: p.name.clone(),
            kind: p.kind,
            rss: p.rss,
            cpu: p.cpu,
        }
    }

    pub fn key(&self) -> Key {
        (self.pid, self.started_at)
    }
}

/// An alert that holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Active {
    pub id: AlertId,
    /// When it started (its bar crossed for its minutes).
    pub since: u64,
    /// When its value first crossed the bar, before the minutes it had to hold.
    pub over_since: u64,
    /// Its value now: bytes (memory, process; free bytes for disk) or a percent (cpu).
    pub value: f64,
    /// Its bar, in the value's unit.
    pub bar: f64,
    pub culprit: Option<Culprit>,
    /// Whether its start was told (or would have been, `notify` on): false within [`REARM`].
    pub notified: bool,
}

/// An alert started or cleared, for the views' events.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    pub id: AlertId,
    pub started: bool,
    pub at: u64,
}

#[derive(Debug, Clone, Default)]
struct Watch {
    over_since: Option<u64>,
    under_since: Option<u64>,
    active: Option<Active>,
    cleared_at: Option<u64>,
    /// CPU summed per process since the crossing (the cpu alert's culprit).
    cpu_sums: HashMap<Key, f64>,
}

/// What one evaluation reads of a value against its bar.
struct Reading {
    value: f64,
    bar: f64,
    /// `value` above `bar` rings (memory, cpu, process); below it, for disk.
    above: bool,
    /// Seconds the crossing must hold before the alert starts.
    hold: u64,
    /// Seconds under the bar (less the hysteresis) before it clears.
    clear: u64,
}

impl Reading {
    fn crossed(&self) -> bool {
        if self.above {
            self.value > self.bar
        } else {
            self.value < self.bar
        }
    }

    fn back(&self) -> bool {
        let margin = self.bar * HYSTERESIS;
        if self.above {
            self.value < self.bar - margin
        } else {
            self.value >= self.bar + margin
        }
    }
}

impl Watch {
    /// One evaluation at `now`; the alert that started, if one did.
    fn step(&mut self, id: AlertId, now: u64, r: &Reading) -> Option<Active> {
        if r.crossed() {
            self.under_since = None;
            let over = *self.over_since.get_or_insert(now);
            if self.active.is_none() && now.saturating_sub(over) >= r.hold {
                let notified = self
                    .cleared_at
                    .is_none_or(|c| now.saturating_sub(c) >= REARM);
                self.active = Some(Active {
                    id,
                    since: now,
                    over_since: over,
                    value: r.value,
                    bar: r.bar,
                    culprit: None,
                    notified,
                });
                return self.active.clone();
            }
        } else if self.active.is_some() {
            if r.back() {
                let under = *self.under_since.get_or_insert(now);
                if now.saturating_sub(under) >= r.clear {
                    self.clear(now);
                }
            } else {
                self.under_since = None;
            }
        } else {
            self.over_since = None;
            self.cpu_sums.clear();
        }
        if let Some(a) = &mut self.active {
            a.value = r.value;
            a.bar = r.bar;
        }
        None
    }

    fn clear(&mut self, now: u64) {
        self.active = None;
        self.over_since = None;
        self.under_since = None;
        self.cleared_at = Some(now);
        self.cpu_sums.clear();
    }

    /// Switched off: forgotten, as if never crossed.
    fn off(&mut self) {
        *self = Watch {
            cleared_at: self.cleared_at,
            ..Watch::default()
        };
    }
}

/// Every alert's state, the events of the last day and nothing else.
#[derive(Debug, Clone, Default)]
pub struct Alerts {
    watches: HashMap<AlertId, Watch>,
    events: VecDeque<Event>,
    /// When the last sample was taken: a sample's CPU is the average since then.
    last_sample: Option<u64>,
}

impl Alerts {
    /// Evaluates memory, CPU and the one-process alert on a sample of the tree. `memory` is the
    /// computer's; `counted` says which kinds count (the server always does). Returns the alerts
    /// that started, their culprits set.
    pub fn on_sample(
        &mut self,
        snap: &Snapshot,
        memory: u64,
        counted: impl Fn(Kind) -> bool,
        s: &AlertSettings,
    ) -> Vec<Active> {
        let now = snap.at;
        // The seconds this sample's CPU stands for: the pace moves between `sampleSeconds` and
        // 10 s, so a sample is weighted by them, not counted once (one second for the first).
        let seconds = self
            .last_sample
            .map_or(1, |last| now.saturating_sub(last).max(1));
        self.last_sample = Some(now);
        let procs: Vec<&Proc> = snap
            .procs
            .iter()
            .filter(|p| p.kind == Kind::Server || counted(p.kind))
            .collect();
        let rss: u64 = procs.iter().map(|p| p.rss).sum();
        let cpu: f64 = procs.iter().map(|p| f64::from(p.cpu)).sum();
        let biggest = procs.iter().copied().max_by_key(|p| p.rss);
        let mut started = Vec::new();

        let mem = Reading {
            value: rss as f64,
            bar: s.memory_bytes(memory) as f64,
            above: true,
            hold: s.memory_minutes * 60,
            clear: CLEAR_AFTER,
        };
        let culprit = biggest.map(Culprit::of);
        self.evaluate(
            AlertId::Memory,
            s.memory && memory > 0,
            now,
            &mem,
            |_| culprit,
            &mut started,
        );

        let cpu_reading = Reading {
            value: cpu,
            bar: s.cpu_percent as f64,
            above: true,
            hold: s.cpu_minutes * 60,
            clear: CLEAR_AFTER,
        };
        self.evaluate(
            AlertId::Cpu,
            s.cpu,
            now,
            &cpu_reading,
            |w| busiest(w, &procs, seconds),
            &mut started,
        );

        let bar = s.process_bytes();
        let over = procs
            .iter()
            .copied()
            .filter(|p| p.rss > bar)
            .max_by_key(|p| p.rss);
        let one = Reading {
            value: over.or(biggest).map_or(0.0, |p| p.rss as f64),
            bar: bar as f64,
            above: true,
            hold: 0,
            clear: CLEAR_AFTER,
        };
        let culprit = over.or(biggest).map(Culprit::of);
        self.evaluate(
            AlertId::Process,
            s.process,
            now,
            &one,
            |_| culprit,
            &mut started,
        );
        started
    }

    /// Evaluates the disk alert on a measurement's free space (`None`: the drive is unknown,
    /// nothing changes).
    pub fn on_disk(&mut self, free: Option<u64>, at: u64, s: &AlertSettings) -> Vec<Active> {
        let mut started = Vec::new();
        let Some(free) = free else {
            if !s.disk {
                self.switch_off(AlertId::Disk, at);
            }
            return started;
        };
        let r = Reading {
            value: free as f64,
            bar: s.disk_free_bytes() as f64,
            above: false,
            hold: 0,
            clear: 0,
        };
        self.evaluate(AlertId::Disk, s.disk, at, &r, |_| None, &mut started);
        started
    }

    /// Clears the alerts switched off since the last evaluation, at once (`now`).
    pub fn apply(&mut self, s: &AlertSettings, now: u64) {
        for (id, on) in [
            (AlertId::Memory, s.memory),
            (AlertId::Cpu, s.cpu),
            (AlertId::Process, s.process),
            (AlertId::Disk, s.disk),
        ] {
            if !on {
                self.switch_off(id, now);
            }
        }
    }

    fn switch_off(&mut self, id: AlertId, now: u64) {
        let w = self.watch(id);
        let held = w.active.is_some();
        w.off();
        if held {
            self.event(id, false, now);
        }
    }

    fn watch(&mut self, id: AlertId) -> &mut Watch {
        self.watches.entry(id).or_default()
    }

    fn evaluate(
        &mut self,
        id: AlertId,
        on: bool,
        now: u64,
        r: &Reading,
        culprit: impl FnOnce(&mut Watch) -> Option<Culprit>,
        started: &mut Vec<Active>,
    ) {
        if !on {
            self.switch_off(id, now);
            return;
        }
        let w = self.watch(id);
        let was = w.active.is_some();
        let start = w.step(id, now, r);
        let blamed = culprit(w);
        // While clearing, the culprit stays the one that was blamed when it held.
        if let Some(a) = &mut w.active
            && (r.crossed() || a.culprit.is_none())
            && blamed.is_some()
        {
            a.culprit = blamed;
        }
        let now_active = w.active.clone();
        match (was, start.is_some(), now_active) {
            (_, true, Some(a)) => {
                self.event(id, true, now);
                started.push(a);
            }
            (true, _, None) => self.event(id, false, now),
            _ => {}
        }
    }

    fn event(&mut self, id: AlertId, started: bool, at: u64) {
        self.events.push_back(Event { id, started, at });
        while self.events.len() > MAX_EVENTS
            || self
                .events
                .front()
                .is_some_and(|e| at.saturating_sub(e.at) > EVENTS_SPAN)
        {
            self.events.pop_front();
        }
    }

    /// The alerts that hold, memory first.
    pub fn active(&self) -> Vec<&Active> {
        AlertId::ALL
            .iter()
            .filter_map(|id| self.watches.get(id).and_then(|w| w.active.as_ref()))
            .collect()
    }

    /// Starts and clears of the day before `now`, oldest first: events are dropped only when a
    /// new one is pushed, so after a quiet day the older ones are filtered out here.
    pub fn events(&self, now: u64) -> impl Iterator<Item = &Event> {
        self.events
            .iter()
            .filter(move |e| now.saturating_sub(e.at) <= EVENTS_SPAN)
    }
}

/// The cpu alert's culprit: adds this sample's CPU times the `seconds` it stands for to each
/// process's sum (its CPU-seconds) while the bar is crossed or the alert holds, then names the
/// running process with the largest sum.
fn busiest(w: &mut Watch, procs: &[&Proc], seconds: u64) -> Option<Culprit> {
    if w.over_since.is_none() && w.active.is_none() {
        return None;
    }
    for p in procs {
        *w.cpu_sums.entry(p.key()).or_default() += f64::from(p.cpu) * seconds as f64;
    }
    let running: HashMap<Key, &Proc> = procs.iter().map(|p| (p.key(), *p)).collect();
    w.cpu_sums.retain(|k, _| running.contains_key(k));
    w.cpu_sums
        .iter()
        .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
        .and_then(|(k, _)| running.get(k))
        .map(|p| Culprit::of(p))
}

#[cfg(test)]
#[path = "alerts_tests.rs"]
mod tests;
