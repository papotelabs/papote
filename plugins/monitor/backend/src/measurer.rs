//! The disk thread: measures Papote's storage once at start, then every 10 minutes (sooner when
//! a tool call shows a workspace not seen before, at most a minute after the last walk began),
//! apart from the sampler so a long walk never
//! delays a sample. Read-only: it lists folders and reads the volume's sizes.
//!
//! The live inputs are read here; what to make of them is `places.rs` and `disk.rs`:
//! - the server (this process's parent): its command line, for `--data-dir`, and its working
//!   folder, for a relative one;
//! - the working folders of the agent sessions, language servers and terminals the sampler
//!   last saw, and of tool calls, for the workspaces' folders;
//! - the volumes, for the data folder's total and free space.

use crate::disk::{Measurement, Places, Volume, measure};
use crate::disk_report::EVERY;
use crate::kind::Kind;
use crate::places::{Bases, data_folder, same_path, workspace_root};
use crate::plugin::Shared;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sysinfo::{Disks, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Kinds whose working folder is a workspace's or a worktree's.
const IN_WORKSPACE: [Kind; 3] = [Kind::Agent, Kind::Lsp, Kind::Terminal];
/// The longest wait for the first snapshot before the first measurement.
const FIRST_SAMPLE_WAIT: Duration = Duration::from_secs(10);

/// The least time between the start of one measurement and the next a new workspace asks for:
/// each is a whole walk, and tool calls may show several workspaces in a row.
pub const MIN_GAP: Duration = Duration::from_secs(60);

/// Measures forever; `unix_now` gives the time. Each walk worth it is shown in the status
/// bar's tray (`walking.rs`).
pub fn measure_forever(shared: &Shared, unix_now: fn() -> u64) {
    let bases = Bases::here();
    let slug = std::env::var("PAPOTE_WORKSPACE").ok();
    let mut sys = System::new();
    let mut disks = Disks::new();
    first_sample(shared);
    let mut last = None;
    loop {
        let started = Instant::now();
        let shown = crate::walking::begin(last);
        let measured = round(shared, || {
            let places = locate(&mut sys, shared, &bases, slug.as_deref())?;
            let mut m = measure(&places, unix_now());
            disks.refresh(true);
            m.volume = volume(&disks, &places.data_folder);
            Some(m)
        });
        drop(shown);
        last = Some(started.elapsed());
        if !measured {
            eprintln!("monitor: cannot find Papote's data folder; disk sizes are not measured");
            return;
        }
        let mut st = shared.lock();
        while let Some(left) = due(started, st.disk.remeasure)
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
        {
            st = match shared.measure.wait_timeout(st, left) {
                Ok((st, _)) => st,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
    }
}

/// One measurement: `measure` locates and walks (`None`: no data folder), then it is recorded and
/// the disk alert evaluated. The request for one is cleared before, not after, so a new workspace
/// seen during the walk, which the walk did not include, asks for the next one.
fn round(shared: &Shared, measure: impl FnOnce() -> Option<Measurement>) -> bool {
    shared.lock().disk.remeasure = false;
    let Some(m) = measure() else {
        return false;
    };
    let mut st = shared.lock();
    st.disk.record(m);
    crate::alerting::after_measurement(&mut st);
    true
}

/// When the measurement after the one that started at `started` is due: [`EVERY`] seconds
/// later, or [`MIN_GAP`] later once a new workspace asked for one.
fn due(started: Instant, remeasure: bool) -> Instant {
    started
        + if remeasure {
            MIN_GAP
        } else {
            Duration::from_secs(EVERY)
        }
}

/// Waits (at most [`FIRST_SAMPLE_WAIT`]) for the sampler's first snapshot, whose processes
/// show the workspaces.
fn first_sample(shared: &Shared) {
    let until = Instant::now() + FIRST_SAMPLE_WAIT;
    while shared.lock().snapshot.procs.is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Where to measure, now.
fn locate(sys: &mut System, shared: &Shared, bases: &Bases, slug: Option<&str>) -> Option<Places> {
    let (cmd, cwd) = server_command(sys);
    let (data, source) = data_folder(&cmd, cwd.as_deref(), bases)?;
    let log_folder = bases.log_folder(&data);
    let (seen, pids) = {
        let st = shared.lock();
        let pids: Vec<Pid> = st
            .snapshot
            .procs
            .iter()
            .filter(|p| IN_WORKSPACE.contains(&p.kind))
            .map(|p| Pid::from_u32(p.pid))
            .collect();
        (st.disk.seen.clone(), pids)
    };
    let mut workspaces: Vec<(PathBuf, Option<String>)> = Vec::new();
    let mut add = |folder: &Path, slug: Option<&str>| {
        let Some(root) = workspace_root(folder) else {
            return;
        };
        match workspaces.iter_mut().find(|(f, _)| same_path(f, &root)) {
            Some((_, known)) => {
                if known.is_none() {
                    *known = slug.map(str::to_owned);
                }
            }
            None => workspaces.push((root, slug.map(str::to_owned))),
        }
    };
    // A tool call comes from this workspace: its folder is the one `PAPOTE_WORKSPACE` names.
    for folder in &seen {
        add(folder, slug);
    }
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        true,
        ProcessRefreshKind::nothing().with_cwd(UpdateKind::Always),
    );
    for pid in pids {
        if let Some(cwd) = sys.process(pid).and_then(|p| p.cwd()) {
            add(cwd, None);
        }
    }
    Some(Places {
        data_folder: data,
        source,
        log_folder,
        workspaces,
    })
}

/// The server's command line and working folder (empty, `None` when unreadable).
fn server_command(sys: &mut System) -> (Vec<String>, Option<PathBuf>) {
    let Ok(me) = sysinfo::get_current_pid() else {
        return (Vec::new(), None);
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[me]),
        true,
        ProcessRefreshKind::nothing(),
    );
    let Some(server) = sys.process(me).and_then(|p| p.parent()) else {
        return (Vec::new(), None);
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[server]),
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_cwd(UpdateKind::Always),
    );
    let Some(p) = sys.process(server) else {
        return (Vec::new(), None);
    };
    let cmd = p
        .cmd()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    (cmd, p.cwd().map(Path::to_path_buf))
}

/// The volume holding `folder`: the one with the longest mount point above it.
fn volume(disks: &Disks, folder: &Path) -> Option<Volume> {
    disks
        .list()
        .iter()
        .filter(|d| is_under(folder, d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count())
        .map(|d| Volume {
            mount: d.mount_point().display().to_string(),
            total: d.total_space(),
            free: d.available_space(),
        })
}

/// Whether `path` is at or below `mount` (without case where the OS ignores it).
fn is_under(path: &Path, mount: &Path) -> bool {
    let depth = mount.components().count();
    let head: PathBuf = path.components().take(depth).collect();
    head.components().count() == depth && same_path(&head, mount)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::Source;

    fn measurement() -> Measurement {
        let places = Places {
            data_folder: "missing-folder-of-a-test".into(),
            source: Source::Default,
            log_folder: None,
            workspaces: vec![],
        };
        measure(&places, 1_800_000_000)
    }

    #[test]
    fn a_workspace_seen_during_a_walk_is_measured_next() {
        let shared = Shared::default();
        shared.lock().disk.remeasure = true;
        let measured = round(&shared, || {
            // A tool call shows a new workspace while the walk runs.
            assert!(shared.lock().disk.saw("C:/new".into()));
            Some(measurement())
        });
        assert!(measured);
        let st = shared.lock();
        assert!(st.disk.last.is_some());
        assert!(st.disk.remeasure, "the walk did not include it");
    }

    #[test]
    fn a_walk_clears_the_request_it_answers() {
        let shared = Shared::default();
        shared.lock().disk.remeasure = true;
        assert!(round(&shared, || Some(measurement())));
        assert!(!shared.lock().disk.remeasure);
        assert!(!round(&shared, || None), "no data folder");
    }

    #[test]
    fn a_new_workspace_waits_at_least_a_minute_after_the_last_walk_began() {
        let t = Instant::now();
        assert_eq!(due(t, false), t + Duration::from_secs(EVERY));
        assert_eq!(due(t, true), t + MIN_GAP);
        assert!(MIN_GAP < Duration::from_secs(EVERY));
    }
}
