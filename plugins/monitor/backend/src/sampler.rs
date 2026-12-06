//! Reading the machine: `papote-server`'s tree, each process's CPU, memory and command line.
//!
//! **The server is this process's parent.** The server starts every native backend itself
//! (`papote-process`, a direct child on every OS), so the parent PID is the server's, and it is
//! alive for as long as Monitor runs: it holds Monitor's stdin. Nothing else is needed (no
//! `--data-dir` match, no core variable). A parent not named `papote-server` is logged and
//! used anyway (a test host, a renamed build).
//!
//! Each sample reads the process table once without opening any process (names, parents, start
//! times), keeps the server's descendants, then opens only those for CPU, memory, executable
//! and command line, so the rest of the computer is not measured, except in all mode (a view
//! asked for "All processes"): then the other processes are read too, for the latest list only.

use crate::history::{Other, Proc, Snapshot};
use crate::kind::{Kind, Seen, classify};
use crate::tree::{Row, descendants};
use std::collections::{HashMap, HashSet};
use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind,
    System, UpdateKind,
};

/// The live reader.
pub struct Sampler {
    sys: System,
    me: u32,
    root: u32,
    cpus: usize,
}

impl Sampler {
    /// Finds the server (this process's parent) and the machine's processors and memory.
    pub fn new() -> Result<Sampler, String> {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing())
                .with_memory(MemoryRefreshKind::nothing().with_ram()),
        );
        let me = sysinfo::get_current_pid().map_err(|e| format!("no PID of my own: {e}"))?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[me]),
            true,
            ProcessRefreshKind::nothing(),
        );
        let root = sys
            .process(me)
            .and_then(|p| p.parent())
            .ok_or("this process has no parent: papote-server starts Monitor")?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[root]),
            true,
            ProcessRefreshKind::nothing(),
        );
        let name = sys
            .process(root)
            .map(|p| p.name().to_string_lossy().into_owned())
            .ok_or_else(|| format!("my parent, PID {root}, is gone"))?;
        if !crate::kind::program(&name).starts_with("papote-server") {
            eprintln!(
                "monitor: my parent is {name} (PID {root}), not papote-server; watching it anyway"
            );
        }
        let cpus = sys.cpus().len().max(1);
        Ok(Sampler {
            sys,
            me: me.as_u32(),
            root: root.as_u32(),
            cpus,
        })
    }

    /// Logical processors: CPU is a share of all of them.
    pub fn cpus(&self) -> usize {
        self.cpus
    }

    /// The computer's memory, bytes.
    pub fn memory(&self) -> u64 {
        self.sys.total_memory()
    }

    /// The tree now, at `at` (seconds since the Unix epoch). A process's first sample reads 0%
    /// CPU: CPU is measured between two samples. With `all`, also every other process of the
    /// computer (not Papote's tree; PID 0, the idle pseudo-process, left out), else none.
    pub fn sample(&mut self, at: u64, all: bool) -> (Snapshot, Vec<Other>) {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let rows: Vec<Row> = self
            .sys
            .processes()
            .values()
            .map(|p| Row {
                pid: p.pid().as_u32(),
                parent: p.parent().map(Pid::as_u32),
                start: p.start_time(),
            })
            .collect();
        let members = descendants(self.root, &rows);
        let pids: Vec<Pid> = members.iter().map(|m| Pid::from_u32(m.pid)).collect();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&pids),
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        let tree: HashSet<u32> = members.iter().map(|m| m.pid).collect();
        let mut kinds: HashMap<u32, Kind> = HashMap::new();
        let mut procs = Vec::with_capacity(members.len());
        for m in members {
            let Some(p) = self.sys.process(Pid::from_u32(m.pid)) else {
                continue; // ended between the two reads
            };
            let name = p.name().to_string_lossy().into_owned();
            let exe = p.exe().map(|e| e.to_string_lossy().into_owned());
            let cmd: Vec<String> = p
                .cmd()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let parent_kind = m.parent.and_then(|pp| kinds.get(&pp).copied());
            let seen = Seen {
                name: &name,
                exe: exe.as_deref(),
                cmd: &cmd,
                is_self: m.pid == self.me,
            };
            // A parent that ended between the reads leaves its children as the server's.
            let kind = classify(&seen, m.parent.map(|_| parent_kind.unwrap_or(Kind::Server)));
            kinds.insert(m.pid, kind);
            procs.push(Proc {
                pid: m.pid,
                parent: m.parent,
                depth: m.depth,
                name,
                exe,
                cmd,
                start: p.start_time(),
                kind,
                cpu: p.cpu_usage() / self.cpus as f32,
                rss: p.memory(),
            });
        }
        let others = if all {
            let rest: Vec<Pid> = self
                .sys
                .processes()
                .keys()
                .filter(|p| !tree.contains(&p.as_u32()) && p.as_u32() != 0)
                .copied()
                .collect();
            self.sys.refresh_processes_specifics(
                ProcessesToUpdate::Some(&rest),
                true,
                ProcessRefreshKind::nothing()
                    .with_cpu()
                    .with_memory()
                    .with_cmd(UpdateKind::OnlyIfNotSet)
                    .with_exe(UpdateKind::OnlyIfNotSet),
            );
            rest.iter()
                .filter_map(|pid| self.sys.process(*pid))
                .map(|p| Other {
                    pid: p.pid().as_u32(),
                    parent: p.parent().map(Pid::as_u32),
                    name: p.name().to_string_lossy().into_owned(),
                    exe: p.exe().map(|e| e.to_string_lossy().into_owned()),
                    cmd: p
                        .cmd()
                        .iter()
                        .map(|a| a.to_string_lossy().into_owned())
                        .collect(),
                    start: p.start_time(),
                    cpu: p.cpu_usage() / self.cpus as f32,
                    rss: p.memory(),
                })
                .collect()
        } else {
            Vec::new()
        };
        (Snapshot { at, procs }, others)
    }
}
