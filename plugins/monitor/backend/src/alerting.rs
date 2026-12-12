//! The alerts against the shared state: evaluated after each sample (memory, CPU, one process)
//! and each disk measurement, their notices queued and sent from the sampler thread, the status
//! items pushed when their value changes, and the `alerts` handler's answer.
//!
//! **Notices.** Papote drops a plugin's notice within 5 s of its last one and the same title
//! within 10 minutes (`crates/papote-core/src/plugin/plugin_notice.rs`). Two alerts can start
//! on one sample, so notices wait in a queue and go out one per sample at least
//! [`NOTICE_GAP`] apart. The titles carry the numbers, so a new crossing is not taken for the
//! last one's repeat.

use crate::alerts::{Active, Culprit, Event};
use crate::config::Config;
use crate::history::Snapshot;
use crate::plugin::State;
use crate::series::Range;
use crate::words::{self, ITEMS, NoticeFacts, Usage};
use papote_plugin_sdk::rpc::notification;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

/// Seconds between two notices: more than the core's 5.
pub const NOTICE_GAP: u64 = 6;
/// Notices waiting at most; an older one is dropped first (alerts flapping faster than the gap).
const MAX_QUEUED: usize = 8;

/// What waits to be written and what was last written.
#[derive(Debug, Default)]
pub struct Outgoing {
    notices: VecDeque<(String, String)>,
    last_notice: Option<u64>,
    sent: HashMap<&'static str, Value>,
}

/// The counted processes' memory and CPU in `snap`.
pub fn usage(snap: &Snapshot, config: &Config) -> Usage {
    let (rss, cpu) = snap
        .procs
        .iter()
        .filter(|p| config.counts(p.kind))
        .fold((0u64, 0f32), |(r, c), p| {
            (r.saturating_add(p.rss), c + p.cpu)
        });
    Usage {
        rss,
        cpu,
        sampled: !snap.procs.is_empty(),
    }
}

/// After a sample: evaluates the alerts on it, queues their notices, and gives the lines to
/// write (a notice due, the status items that changed).
pub fn after_sample(st: &mut State) -> Vec<String> {
    let config = st.config.clone();
    let started = st.alerts.on_sample(
        &st.snapshot,
        st.context.memory,
        |k| config.counts(k),
        &config.alerts,
    );
    queue(st, &started);
    lines(st, st.snapshot.at)
}

/// After a disk measurement: evaluates the disk alert and queues its notice; the sampler
/// writes it with its next lines.
pub fn after_measurement(st: &mut State) {
    let Some(m) = &st.disk.last else {
        return;
    };
    let free = m.volume.as_ref().map(|v| v.free);
    let at = m.at;
    let settings = st.config.alerts;
    let started = st.alerts.on_disk(free, at, &settings);
    queue(st, &started);
}

/// The settings changed: an alert switched off clears at once.
pub fn after_settings(st: &mut State) {
    let settings = st.config.alerts;
    let now = st.snapshot.at;
    st.alerts.apply(&settings, now);
}

fn queue(st: &mut State, started: &[Active]) {
    if !st.config.alerts.notify {
        return;
    }
    for a in started.iter().filter(|a| a.notified) {
        let facts = facts(st, a);
        let minutes = words::minutes(a.id, &st.config.alerts);
        let notice = words::notice(a, minutes, &facts);
        let out = &mut st.outgoing;
        if out.notices.len() == MAX_QUEUED {
            out.notices.pop_front();
        }
        out.notices.push_back(notice);
    }
}

fn facts(st: &State, a: &Active) -> NoticeFacts {
    let now = st.snapshot.at;
    let climb = a.culprit.as_ref().and_then(|c| {
        let tracked = st.history.process(c.key())?;
        words::climb(&tracked.series.points(Range::Hour, now), now, c.rss)
    });
    let last = st.disk.last.as_ref();
    NoticeFacts {
        memory: st.context.memory,
        climb,
        mount: last
            .and_then(|m| m.volume.as_ref())
            .map(|v| v.mount.clone()),
        data_folder: last.map(|m| m.data_folder_size()),
    }
}

/// The lines due at `now`: one queued notice when the gap allows, and each status item whose
/// value changed since it was last written.
pub fn lines(st: &mut State, now: u64) -> Vec<String> {
    let mut out = Vec::new();
    let gap_ok = st
        .outgoing
        .last_notice
        .is_none_or(|t| now.saturating_sub(t) >= NOTICE_GAP);
    if gap_ok && let Some((title, body)) = st.outgoing.notices.pop_front() {
        st.outgoing.last_notice = Some(now);
        out.push(notification(
            "notice",
            json!({ "title": title, "body": body }),
        ));
    }
    for item in ITEMS {
        let value = status(st, item);
        if st.outgoing.sent.get(item) != Some(&value) {
            out.push(notification(
                "status.changed",
                json!({ "id": item, "value": value }),
            ));
            st.outgoing.sent.insert(item, value);
        }
    }
    out
}

/// Status item `item`'s value now (the `status` handler's answer too).
pub fn status(st: &State, item: &str) -> Value {
    let usage = usage(&st.snapshot, &st.config);
    words::status(item, usage, &st.alerts.active(), st.workspace.as_deref())
}

/// The `alerts` handler's answer: the settings the views draw thresholds with, the alerts that
/// hold with their culprits, and the last day's starts and clears.
pub fn report(st: &State) -> Value {
    let a = &st.config.alerts;
    let memory = st.context.memory;
    let active: Vec<Value> = st.alerts.active().into_iter().map(active_json).collect();
    let events: Vec<Value> = st.alerts.events(st.snapshot.at).map(event_json).collect();
    json!({
        "settings": {
            "notify": a.notify,
            "memory": {
                "on": a.memory,
                "percent": a.memory_percent,
                "minutes": a.memory_minutes,
                "bytes": (memory > 0).then(|| a.memory_bytes(memory)),
            },
            "cpu": { "on": a.cpu, "percent": a.cpu_percent, "minutes": a.cpu_minutes },
            "disk": { "on": a.disk, "freeGb": a.disk_free_gb, "bytes": a.disk_free_bytes() },
            "process": { "on": a.process, "gb": a.process_gb, "bytes": a.process_bytes() },
        },
        "active": active,
        "events": events,
    })
}

fn active_json(a: &Active) -> Value {
    json!({
        "id": a.id.as_str(),
        "since": a.since,
        "overSince": a.over_since,
        "value": a.value,
        "bar": a.bar,
        "notified": a.notified,
        "culprit": a.culprit.as_ref().map(culprit_json),
    })
}

fn culprit_json(c: &Culprit) -> Value {
    json!({
        "pid": c.pid,
        "startedAt": c.started_at,
        "name": c.name,
        "kind": c.kind.as_str(),
        "rssBytes": c.rss,
        "cpuPercent": c.cpu,
    })
}

fn event_json(e: &Event) -> Value {
    json!({
        "id": e.id.as_str(),
        "state": if e.started { "started" } else { "cleared" },
        "at": e.at,
    })
}

#[cfg(test)]
#[path = "alerting_tests.rs"]
mod tests;
