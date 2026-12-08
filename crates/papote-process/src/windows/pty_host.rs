//! Ties every pseudoconsole host this process starts to this process's life.
//!
//! `CreatePseudoConsole` starts the host (`conhost.exe`, or `OpenConsole.exe`) as a child of
//! this process, outside the terminal's job. The host is meant to leave once its pipes break,
//! and usually does, in milliseconds. But when the process that owns it dies, a host
//! sometimes stays forever, with every pipe broken, no client and no parent (*verified*
//! 2026-12-05: 1 death in 3 while this process started other programs, idle at 0 % CPU; an
//! outer job's end killed it, nothing else did). So each host joins a kill-on-close Job
//! object whose only handle this process holds, never inheritable: when the process ends,
//! however it ends, the kernel closes that handle and ends every host still there.
//!
//! A host that ends on its own, as a closed console's does, leaves the job by ending: the job
//! never ends one early, and is never closed while this process lives.

use super::pty_front::{Entry, processes};
use super::{new_job, raw};
use std::collections::HashSet;
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::OnceLock;
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, IsProcessInJob};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SET_QUOTA, PROCESS_TERMINATE,
};
use windows::core::BOOL;

/// The hosts' job, made with the first terminal and never closed while this process lives.
static HOSTS: OnceLock<OwnedHandle> = OnceLock::new();

/// The job every host of this process is in. A failure to make it fails the terminal being
/// opened (one that could outlive this process is not started) and is tried again by the next.
pub(super) fn hosts_job() -> io::Result<&'static OwnedHandle> {
    if let Some(job) = HOSTS.get() {
        return Ok(job);
    }
    // Two first terminals at once would make two jobs: the one not kept is empty, and closes.
    let job = new_job(None)?;
    Ok(HOSTS.get_or_init(|| job))
}

/// The console hosts this process has now: taken, with the spawn lock held, before
/// `CreatePseudoConsole`, so that [`adopt_new_host`] tells the one it starts from the others
/// (this process's own console host, when it was started with a console).
pub(super) fn hosts_now() -> io::Result<HashSet<u32>> {
    let me = std::process::id();
    Ok(hosts_of(me, &processes()?, &HashSet::new()))
}

/// The pids of `entries` that are console hosts of the process `me`, but not in `before`. A
/// host is told by its parent and its name.
fn hosts_of(me: u32, entries: &[Entry], before: &HashSet<u32>) -> HashSet<u32> {
    entries
        .iter()
        .filter(|e| e.parent == me && !before.contains(&e.pid))
        .filter(|e| {
            e.name.eq_ignore_ascii_case("conhost.exe")
                || e.name.eq_ignore_ascii_case("OpenConsole.exe")
        })
        .map(|e| e.pid)
        .collect()
}

/// Puts the host `CreatePseudoConsole` has just started into the hosts' job: a host of this
/// process that was not among `before` ([`hosts_now`]), started after this process (an older
/// process whose dead parent had this id is not one). Called with the spawn lock held, which
/// every pseudoconsole of this crate is made under. An error when there is none: the host
/// would not end with this process.
pub(super) fn adopt_new_host(before: &HashSet<u32>) -> io::Result<()> {
    let job = hosts_job()?;
    let me = std::process::id();
    let born = started(current_process())?;
    let mut adopted = false;
    for pid in hosts_of(me, &processes()?, before) {
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA | PROCESS_TERMINATE;
        // SAFETY: opening a process by id; the handle is closed by the `OwnedHandle`. A host
        // that has ended since the snapshot fails to open, and is left.
        let Ok(handle) = (unsafe { OpenProcess(access, false, pid) }) else {
            continue;
        };
        // SAFETY: the call succeeded: the handle is new and ours.
        let host = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        if in_job(&host, job)? || started(HANDLE(raw(&host)))? < born {
            continue;
        }
        // SAFETY: both handles are open, with the access the call asks for.
        unsafe { AssignProcessToJobObject(HANDLE(raw(job)), HANDLE(raw(&host))) }?;
        adopted = true;
    }
    if adopted {
        Ok(())
    } else {
        Err(io::Error::other(
            "the pseudoconsole's host was not found among this process's children",
        ))
    }
}

fn current_process() -> HANDLE {
    // SAFETY: a pseudo handle to this process, valid everywhere in it and never closed.
    unsafe { GetCurrentProcess() }
}

fn in_job(process: &OwnedHandle, job: &OwnedHandle) -> io::Result<bool> {
    let mut result = BOOL(0);
    // SAFETY: both handles are open; `result` is a valid place to write.
    unsafe { IsProcessInJob(HANDLE(raw(process)), Some(HANDLE(raw(job))), &mut result) }?;
    Ok(result.as_bool())
}

/// When `process` started, in 100 ns ticks since 1601.
fn started(process: HANDLE) -> io::Result<u64> {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: the handle is open with query access; the four out-pointers are valid.
    unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }?;
    Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pid: u32, parent: u32, name: &str) -> Entry {
        Entry {
            pid,
            parent,
            name: name.into(),
        }
    }

    #[test]
    fn only_a_host_born_since_the_snapshot_is_new() {
        let entries = [
            entry(10, 1, "conhost.exe"),
            entry(11, 1, "CONHOST.EXE"),
            entry(12, 1, "OpenConsole.exe"),
            entry(13, 2, "conhost.exe"),
            entry(14, 1, "cmd.exe"),
        ];
        let none = HashSet::new();
        assert_eq!(hosts_of(1, &entries, &none), HashSet::from([10, 11, 12]));
        // The server's own console host was there before the pseudoconsole's.
        let before = HashSet::from([10]);
        assert_eq!(hosts_of(1, &entries, &before), HashSet::from([11, 12]));
        let all = HashSet::from([10, 11, 12]);
        assert!(hosts_of(1, &entries, &all).is_empty(), "none new: an error");
    }
}
