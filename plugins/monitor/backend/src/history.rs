//! What the sampler measured: the last snapshot of the tree, and the history of every process,
//! of each kind and of the total, in memory only (wiki: Monitor plugin › To decide: where and
//! how history is stored). A restart of the backend starts it empty.

use crate::kind::Kind;
use crate::owners::Owned;
use crate::series::Series;
use std::collections::{BTreeMap, HashMap};

/// The history of ended processes kept at most; the longest-gone are dropped first. An agent's
/// build can start thousands of short processes (one per `rustc`) in an hour.
pub const MAX_ENDED: usize = 2000;

/// One process of a snapshot, in tree order.
#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub pid: u32,
    /// Its parent in the tree; `None` for the server.
    pub parent: Option<u32>,
    pub depth: usize,
    /// The program's name as the system lists it (`rust-analyzer.exe`).
    pub name: String,
    pub exe: Option<String>,
    /// Its command line, the program first.
    pub cmd: Vec<String>,
    /// Start time, seconds since the Unix epoch.
    pub start: u64,
    pub kind: Kind,
    /// CPU, percent of the whole computer.
    pub cpu: f32,
    /// Resident memory (the working set on Windows), bytes.
    pub rss: u64,
    /// Who owns it, as the core says ([`crate::owners`]); `None` when unknown.
    pub owner: Option<Owned>,
    /// The working folder of a terminal session's shell (the process its owner's row names).
    pub folder: Option<String>,
}

impl Proc {
    /// What names a process across samples: a PID is reused, a PID and a start time are not.
    pub fn key(&self) -> Key {
        (self.pid, self.start)
    }
}

/// A process of the computer that is not Papote's: read only in "all" mode, never stored in
/// the history, counted in no total, kind or alert. Its command line is never read: it may hold
/// another program's token.
#[derive(Debug, Clone, PartialEq)]
pub struct Other {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub exe: Option<String>,
    /// Start time, seconds since the Unix epoch.
    pub start: u64,
    /// CPU, percent of the whole computer.
    pub cpu: f32,
    pub rss: u64,
}

/// A process across samples: its PID and start time.
pub type Key = (u32, u64);

/// The tree at one moment, the server first, a parent always before its children.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    /// Seconds since the Unix epoch.
    pub at: u64,
    pub procs: Vec<Proc>,
}

/// A process's history and what it was last seen as.
#[derive(Debug, Clone)]
pub struct Tracked {
    pub name: String,
    pub kind: Kind,
    pub series: Series,
    /// When it was last in a snapshot.
    pub last_seen: u64,
}

/// Every series kept.
#[derive(Debug, Clone)]
pub struct History {
    total: Series,
    kinds: BTreeMap<Kind, Series>,
    procs: HashMap<Key, Tracked>,
    /// Each conversation's processes summed, by conversation id, while it has some.
    conversations: HashMap<String, Series>,
}

impl Default for History {
    fn default() -> Self {
        History {
            total: Series::default(),
            kinds: Kind::ALL
                .into_iter()
                .map(|k| (k, Series::default()))
                .collect(),
            procs: HashMap::new(),
            conversations: HashMap::new(),
        }
    }
}

impl History {
    /// Adds `snap`, then drops what is older than `retention` seconds. Every kind gets a point,
    /// 0 when none of it runs, so charts have no holes; the total counts only the kinds
    /// `counted` (the `kinds` setting; the server always counts).
    pub fn record(&mut self, snap: &Snapshot, counted: impl Fn(Kind) -> bool, retention: u64) {
        let mut sums: BTreeMap<Kind, (f32, u64)> =
            Kind::ALL.into_iter().map(|k| (k, (0.0, 0))).collect();
        let mut conversations: HashMap<&str, (f32, u64)> = HashMap::new();
        for p in &snap.procs {
            let sum = sums.entry(p.kind).or_default();
            sum.0 += p.cpu;
            sum.1 = sum.1.saturating_add(p.rss);
            if let Some(id) = p.owner.as_ref().and_then(Owned::conversation) {
                let sum = conversations.entry(id).or_default();
                sum.0 += p.cpu;
                sum.1 = sum.1.saturating_add(p.rss);
            }
            let tracked = self.procs.entry(p.key()).or_insert_with(|| Tracked {
                name: p.name.clone(),
                kind: p.kind,
                series: Series::default(),
                last_seen: snap.at,
            });
            tracked.kind = p.kind;
            tracked.last_seen = snap.at;
            tracked.series.push(snap.at, p.cpu, p.rss);
        }
        let mut total = (0.0, 0u64);
        for (kind, (cpu, rss)) in &sums {
            if *kind == Kind::Server || counted(*kind) {
                total.0 += cpu;
                total.1 = total.1.saturating_add(*rss);
            }
            self.kinds
                .entry(*kind)
                .or_default()
                .push(snap.at, *cpu, *rss);
        }
        self.total.push(snap.at, total.0, total.1);
        for (id, (cpu, rss)) in conversations {
            self.conversations
                .entry(id.to_string())
                .or_default()
                .push(snap.at, cpu, rss);
        }
        self.prune(snap.at, retention);
    }

    fn prune(&mut self, now: u64, retention: u64) {
        self.total.prune(now, retention);
        for series in self.kinds.values_mut() {
            series.prune(now, retention);
        }
        self.conversations.retain(|_, s| {
            s.prune(now, retention);
            !s.is_empty()
        });
        self.procs.retain(|_, t| {
            t.series.prune(now, retention);
            !t.series.is_empty()
        });
        let ended: Vec<(u64, Key)> = self
            .procs
            .iter()
            .filter(|(_, t)| t.last_seen < now)
            .map(|(k, t)| (t.last_seen, *k))
            .collect();
        if ended.len() > MAX_ENDED {
            let mut ended = ended;
            ended.sort_unstable();
            for (_, key) in &ended[..ended.len() - MAX_ENDED] {
                self.procs.remove(key);
            }
        }
    }

    /// Empties every series (**Clear the history**).
    pub fn clear(&mut self) {
        *self = History::default();
    }

    /// The total of the counted kinds.
    pub fn total(&self) -> &Series {
        &self.total
    }

    /// One kind's sum.
    pub fn kind(&self, kind: Kind) -> Option<&Series> {
        self.kinds.get(&kind)
    }

    /// The sum of one conversation's processes (by its id), while any was sampled in the
    /// retention.
    pub fn conversation(&self, id: &str) -> Option<&Series> {
        self.conversations.get(id)
    }

    /// One process, running or ended.
    pub fn process(&self, key: Key) -> Option<&Tracked> {
        self.procs.get(&key)
    }

    /// The processes whose history is kept, running or ended.
    pub fn processes(&self) -> impl Iterator<Item = (&Key, &Tracked)> {
        self.procs.iter()
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
