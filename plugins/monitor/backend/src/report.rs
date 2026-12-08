//! The answers of the `processes` tool and of the views' handlers, built from the last snapshot
//! and the history. Pure: the caller holds the state.

use crate::config::Config;
use crate::conversations::by_conversation;
use crate::history::{History, Key, Other, Proc, Snapshot};
use crate::kind::{Kind, program, script};
use crate::owners::Owned;
use crate::series::{Point, Range};
use crate::tree::{Member, draw_order, with_ancestors};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The columns of a history point, in order.
pub const COLUMNS: [&str; 5] = [
    "t",
    "cpuPercent",
    "rssBytes",
    "peakCpuPercent",
    "peakRssBytes",
];

/// What is known of the machine and the server, beside the samples.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Context {
    /// Logical processors: CPU percentages are of all of them.
    pub cpus: usize,
    /// The computer's memory, bytes.
    pub memory: u64,
    /// Papote's version, from `initialize`'s `clientInfo`.
    pub version: Option<String>,
    /// Seconds between samples now.
    pub interval: u64,
}

/// A `processes` query: `kind?`, `range?` (default `1h`), `top?`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Query {
    pub kind: Option<Kind>,
    pub range: Range,
    pub top: Option<usize>,
    /// Whether command lines are included (the views'; never the agent tool's).
    pub commands: bool,
}

/// The tree as the tab and the tool show it: the server's facts, the totals of the counted
/// kinds, and the processes in draw order (depth first, heaviest first within a parent), each
/// with its peaks over `query.range`. A filter (`kind`, `top`) keeps the chosen processes and
/// their ancestors, the latter marked `context`.
pub fn processes(
    snap: &Snapshot,
    history: &History,
    config: &Config,
    ctx: &Context,
    q: &Query,
) -> Value {
    let rows: Vec<Value> = chosen_in_order(snap, q)
        .into_iter()
        .map(|(p, context)| process_json(p, history, config, snap.at, q, context))
        .collect();
    let server = snap.procs.first();
    let mut answer = json!({
        "sampledAt": (snap.at != 0).then_some(snap.at),
        "intervalSeconds": ctx.interval,
        "range": q.range.as_str(),
        "server": server.map(|s| json!({ "pid": s.pid, "startedAt": s.start, "version": ctx.version })),
        "machine": { "cpus": ctx.cpus, "memoryBytes": ctx.memory },
        "totals": totals(snap, config),
        "processes": rows,
    });
    // What each conversation holds, asked for with the agents or with every kind.
    if q.kind.is_none_or(|k| k == Kind::Agent) {
        answer["byConversation"] = by_conversation(snap, history, q.range);
    }
    answer
}

/// The processes `q` keeps, in draw order, each with whether it is there only as context.
fn chosen_in_order<'a>(snap: &'a Snapshot, q: &Query) -> Vec<(&'a Proc, bool)> {
    let members: Vec<Member> = snap
        .procs
        .iter()
        .map(|p| Member {
            pid: p.pid,
            parent: p.parent,
            depth: p.depth,
        })
        .collect();
    let procs: HashMap<u32, &Proc> = snap.procs.iter().map(|p| (p.pid, p)).collect();
    let by_pid = |pid: u32| procs.get(&pid).copied();
    let mut chosen: Vec<&Proc> = snap
        .procs
        .iter()
        .filter(|p| q.kind.is_none_or(|k| p.kind == k))
        .collect();
    if let Some(top) = q.top {
        chosen.sort_by(|a, b| b.rss.cmp(&a.rss).then(a.pid.cmp(&b.pid)));
        chosen.truncate(top);
    }
    let filtered = q.kind.is_some() || q.top.is_some();
    let chosen: HashSet<u32> = chosen.iter().map(|p| p.pid).collect();
    let (kept, context) = if filtered {
        with_ancestors(&members, &chosen)
    } else {
        (chosen, HashSet::new())
    };
    let kept_members: Vec<Member> = members
        .into_iter()
        .filter(|m| kept.contains(&m.pid))
        .collect();
    draw_order(&kept_members, |pid| by_pid(pid).map_or(0, |p| p.rss))
        .into_iter()
        .filter_map(|m| Some((by_pid(m.pid)?, context.contains(&m.pid))))
        .collect()
}

fn process_json(
    p: &Proc,
    history: &History,
    config: &Config,
    now: u64,
    q: &Query,
    context: bool,
) -> Value {
    let (peak_rss, peak_cpu) = history
        .process(p.key())
        .map_or((p.rss, p.cpu), |t| t.series.peaks(q.range, now));
    let mut row = json!({
        "pid": p.pid,
        "parentPid": p.parent,
        "depth": p.depth,
        "name": program(&p.name),
        "kind": p.kind.as_str(),
        "counted": config.counts(p.kind),
        "cpuPercent": percent(p.cpu),
        "rssBytes": p.rss,
        "peakCpuPercent": percent(peak_cpu),
        "peakRssBytes": peak_rss,
        "startedAt": p.start,
        "owner": p.owner.as_ref().map(Owned::json),
    });
    if let Some(s) = detail(p) {
        row["script"] = s.into();
    }
    if context {
        row["context"] = true.into();
    }
    if q.commands {
        row["command"] = json!(p.cmd);
        row["exe"] = json!(p.exe);
        if let Some(folder) = &p.folder {
            row["folder"] = folder.as_str().into();
        }
    }
    row
}

/// What an interpreter runs (`node` → `tsserver.js`), the one part of a command line the agent
/// tool shows: a command line may hold a token.
fn detail(p: &Proc) -> Option<String> {
    let name = program(&p.name);
    ["node", "bun", "deno", "python", "python3"]
        .contains(&name.as_str())
        .then(|| script(&p.cmd))
        .flatten()
}

/// The `others` and `othersTotal` fields of a `processes` answer made with `all: true`: the
/// computer's other processes, biggest memory first (then lowest PID), with the same field
/// names as `processes` (`parentPid`, `exe`, `startedAt`, `cpuPercent`, `rssBytes`; never a
/// command line), and their sums.
pub fn others(list: &[Other]) -> (Value, Value) {
    let mut sorted: Vec<&Other> = list.iter().collect();
    sorted.sort_by(|a, b| b.rss.cmp(&a.rss).then(a.pid.cmp(&b.pid)));
    let rows: Vec<Value> = sorted
        .iter()
        .map(|o| {
            json!({
                "pid": o.pid,
                "parentPid": o.parent,
                "name": program(&o.name),
                "exe": o.exe,
                "startedAt": o.start,
                "cpuPercent": percent(o.cpu),
                "rssBytes": o.rss,
            })
        })
        .collect();
    let cpu: f32 = list.iter().map(|o| o.cpu).sum();
    let rss = list.iter().fold(0u64, |s, o| s.saturating_add(o.rss));
    (
        Value::Array(rows),
        json!({ "cpuPercent": percent(cpu), "rssBytes": rss }),
    )
}

/// The sums over the counted kinds, and per kind.
fn totals(snap: &Snapshot, config: &Config) -> Value {
    let mut by_kind: BTreeMap<&str, (usize, f32, u64)> = Kind::ALL
        .iter()
        .map(|k| (k.as_str(), (0, 0.0, 0)))
        .collect();
    let mut all = (0usize, 0f32, 0u64);
    for p in &snap.procs {
        let k = by_kind.entry(p.kind.as_str()).or_default();
        *k = (k.0 + 1, k.1 + p.cpu, k.2.saturating_add(p.rss));
        if config.counts(p.kind) {
            all = (all.0 + 1, all.1 + p.cpu, all.2.saturating_add(p.rss));
        }
    }
    let sum = |(n, cpu, rss): (usize, f32, u64)| json!({ "processes": n, "cpuPercent": percent(cpu), "rssBytes": rss });
    // Each kind says whether it counts (the `kinds` setting), so the Memory page leaves an
    // unticked kind out of its stack as the totals do.
    let kinds: Map<String, Value> = Kind::ALL
        .iter()
        .map(|k| {
            let mut v = sum(by_kind[k.as_str()]);
            v["counted"] = config.counts(*k).into();
            (k.as_str().to_string(), v)
        })
        .collect();
    let mut out = sum(all);
    out["byKind"] = Value::Object(kinds);
    out
}

/// The history of the total and of each kind over `range`.
pub fn kinds_history(history: &History, range: Range, now: u64) -> Value {
    let kinds: Map<String, Value> = Kind::ALL
        .iter()
        .map(|k| {
            let points = history
                .kind(*k)
                .map(|s| s.points(range, now))
                .unwrap_or_default();
            (k.as_str().to_string(), points_json(&points))
        })
        .collect();
    json!({
        "range": range.as_str(),
        "columns": COLUMNS,
        "total": points_json(&history.total().points(range, now)),
        "kinds": kinds,
    })
}

/// The history of one process over `range`: the one with `start` when given, else the running
/// or most recently seen process with that PID. `None` when none is kept.
pub fn process_history(
    history: &History,
    pid: u32,
    start: Option<u64>,
    range: Range,
    now: u64,
) -> Option<Value> {
    let (key, tracked) = history
        .processes()
        .filter(|((p, s), _)| *p == pid && start.is_none_or(|w| w == *s))
        .max_by_key(|(_, t)| t.last_seen)?;
    let (pid, started): Key = *key;
    Some(json!({
        "range": range.as_str(),
        "columns": COLUMNS,
        "process": {
            "pid": pid,
            "startedAt": started,
            "name": program(&tracked.name),
            "kind": tracked.kind.as_str(),
            "lastSeen": tracked.last_seen,
        },
        "points": points_json(&tracked.series.points(range, now)),
    }))
}

fn points_json(points: &[Point]) -> Value {
    points
        .iter()
        .map(|p| json!([p.t, percent(p.cpu), p.rss, percent(p.cpu_max), p.rss_max]))
        .collect()
}

/// A percentage to two decimals.
fn percent(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
