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
//! asked for "All processes"): then the other processes are read too, for the latest list only,
//! and never their command line (it may hold another program's token): name, executable, CPU
//! and memory.
//!
//! The executable and command line are asked of a process only until they came, a few tries at
//! most ([`Asked`]): a protected process would otherwise be opened again at every sample.
//!
//! **Threads are not processes.** On Linux, sysinfo lists each task (thread) of a process as an
//! entry of its own, its process as parent and the process's whole memory as its own, unless a
//! refresh leaves tasks out: every refresh here does ([`nothing`]), and the table is read through
//! [`processes`], which drops an entry sysinfo still marks as a thread. Windows and macOS list
//! processes only.

use crate::asked::Asked;
use crate::history::{Key, Other, Proc, Snapshot};
use crate::kind::{Kind, Seen, classify};
use crate::owners::{Owned, Owners};
use crate::tree::{Listed, Row, descendants, processes};
use std::collections::{HashMap, HashSet};
use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind,
    System, ThreadKind, UpdateKind,
};

/// What every refresh starts from: nothing read, and no Linux task listed as a process
/// (`ProcessRefreshKind::nothing()` still lists them, and reads each process's task folder).
pub(crate) fn nothing() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing().without_tasks()
}

/// The live reader.
pub struct Sampler {
    sys: System,
    me: u32,
    root: u32,
    cpus: usize,
    /// Papote's processes asked for their executable and command line.
    asked_tree: Asked,
    /// The other processes asked for their executable (all mode).
    asked_others: Asked,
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
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[me]), true, nothing());
        let root = sys
            .process(me)
            .and_then(|p| p.parent())
            .ok_or("this process has no parent: papote-server starts Monitor")?;
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[root]), true, nothing());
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
            asked_tree: Asked::default(),
            asked_others: Asked::default(),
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
    /// computer (not Papote's tree; PID 0, the idle pseudo-process, left out), else none. Each
    /// process of the tree gets its owner from `owners`, the core's last answer, or its parent's.
    pub fn sample(&mut self, at: u64, all: bool, owners: &Owners) -> (Snapshot, Vec<Other>) {
        self.sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, nothing());
        let listed: Vec<Listed> = self
            .sys
            .processes()
            .values()
            .map(|p| Listed {
                row: Row {
                    pid: p.pid().as_u32(),
                    parent: p.parent().map(Pid::as_u32),
                    start: p.start_time(),
                },
                // A kernel thread is listed as a process of its own (`ps -e` shows it), and is
                // never Papote's: its parent is kthreadd.
                thread: p.thread_kind() == Some(ThreadKind::Userland),
            })
            .collect();
        let rows = processes(&listed);
        let members = descendants(self.root, &rows);
        let starts: HashMap<u32, u64> = rows.iter().map(|r| (r.pid, r.start)).collect();
        let keys: Vec<Key> = members
            .iter()
            .map(|m| (m.pid, starts.get(&m.pid).copied().unwrap_or(0)))
            .collect();
        refresh(&mut self.sys, &mut self.asked_tree, &keys, true);
        let tree: HashSet<u32> = members.iter().map(|m| m.pid).collect();
        let mut kinds: HashMap<u32, Kind> = HashMap::new();
        let mut owned: HashMap<u32, Owned> = HashMap::new();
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
            let by_rules = classify(&seen, m.parent.map(|_| parent_kind.unwrap_or(Kind::Server)));
            let parent_owner = m.parent.and_then(|pp| owned.get(&pp));
            let (kind, owner) = owners.attribute(m.pid, p.start_time(), parent_owner, by_rules);
            kinds.insert(m.pid, kind);
            if let Some(owner) = &owner {
                owned.insert(m.pid, owner.clone());
            }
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
                owner,
                folder: None,
            });
        }
        self.read_folders(&mut procs);
        let others = if all {
            let rest: Vec<Key> = rows
                .iter()
                .filter(|r| !tree.contains(&r.pid) && r.pid != 0)
                .map(|r| (r.pid, r.start))
                .collect();
            refresh(&mut self.sys, &mut self.asked_others, &rest, false);
            rest.iter()
                .filter_map(|(pid, _)| self.sys.process(Pid::from_u32(*pid)))
                .map(|p| Other {
                    pid: p.pid().as_u32(),
                    parent: p.parent().map(Pid::as_u32),
                    name: p.name().to_string_lossy().into_owned(),
                    exe: p.exe().map(|e| e.to_string_lossy().into_owned()),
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

    /// Reads the working folder of each terminal session's shell (the process its owner's row
    /// names, not what it runs), for "Terminal · pwsh in shell". Read at every sample: the person
    /// changes folder in it.
    fn read_folders(&mut self, procs: &mut [Proc]) {
        let shells: Vec<Pid> = procs
            .iter()
            .filter(|p| {
                p.owner
                    .as_ref()
                    .is_some_and(|o| !o.inherited && o.is_terminal())
            })
            .map(|p| Pid::from_u32(p.pid))
            .collect();
        if shells.is_empty() {
            return;
        }
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&shells),
            false,
            nothing().with_cwd(UpdateKind::Always),
        );
        for p in procs
            .iter_mut()
            .filter(|p| shells.contains(&Pid::from_u32(p.pid)))
        {
            p.folder = self
                .sys
                .process(Pid::from_u32(p.pid))
                .and_then(|q| q.cwd())
                .map(|c| c.to_string_lossy().into_owned());
        }
    }
}

/// Reads CPU and memory of the processes `keys` names, and asks those `asked` still asks for
/// their executable, and with `cmd` their command line too. Each process is refreshed once, so
/// its CPU stays measured over the whole interval since the last sample.
fn refresh(sys: &mut System, asked: &mut Asked, keys: &[Key], cmd: bool) {
    let (ask, known): (Vec<Key>, Vec<Key>) = keys.iter().partition(|k| asked.to_ask(**k));
    let pids = |keys: &[Key]| -> Vec<Pid> { keys.iter().map(|(p, _)| Pid::from_u32(*p)).collect() };
    let usage = nothing().with_cpu().with_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids(&known)), true, usage);
    let mut asking = usage.with_exe(UpdateKind::OnlyIfNotSet);
    if cmd {
        asking = asking.with_cmd(UpdateKind::OnlyIfNotSet);
    }
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids(&ask)), true, asking);
    for key in &ask {
        let got = sys
            .process(Pid::from_u32(key.0))
            .is_some_and(|p| p.exe().is_some() && (!cmd || !p.cmd().is_empty()));
        asked.answered(*key, got);
    }
    asked.keep_only(&keys.iter().copied().collect());
}

/// The live table on Linux, where sysinfo would list threads as processes.
#[cfg(all(test, target_os = "linux"))]
#[path = "sampler_tests.rs"]
mod tests;
