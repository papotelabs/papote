//! The memory a tree of processes holds on Windows: the sum of its processes' commit charge
//! (`PrivateUsage`), the quantity a Job object's memory limit (`JobMemoryLimit`) counts, so a
//! reading and the limit agree.
//!
//! Windows keeps no current figure for a job (only its peak, [`peak_of_job`]): the job's
//! processes are listed and each one's charge is read. A process that ends between the two is
//! counted as nothing.

use super::pty_front::{Entry, job_members, processes};
use super::raw;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::{HANDLE, STILL_ACTIVE};
use windows::Win32::System::JobObjects::{
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    QueryInformationJobObject,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// The commit charge of the processes of `job`, in bytes.
pub(crate) fn of_job(job: &OwnedHandle) -> io::Result<u64> {
    Ok(job_members(job)?.into_iter().map(commit_of).sum())
}

/// The highest commit charge the processes of `job` have held together, in bytes: tracked by
/// the OS, so it sees a peak no polling caught (the one that met the job's limit).
pub(crate) fn peak_of_job(job: &OwnedHandle) -> io::Result<u64> {
    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // SAFETY: the job handle is open (held by the caller); the pointer and size describe `info`,
    // which outlives the call.
    unsafe {
        QueryInformationJobObject(
            Some(HANDLE(raw(job))),
            JobObjectExtendedLimitInformation,
            (&raw mut info).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            None,
        )
    }?;
    Ok(info.PeakJobMemoryUsed as u64)
}

/// The commit charge of `root` and every process under it, found by the parent each names: for
/// a child `process-wrap` started, whose Job object it keeps to itself. A process whose parent
/// ended before the reading is not found under it (Windows does not re-parent). Nothing once
/// `root` has ended: its id names no tree any more.
pub(crate) fn of_tree(root: u32) -> io::Result<u64> {
    if !running(root) {
        return Ok(0);
    }
    Ok(tree(root, &processes()?).into_iter().map(commit_of).sum())
}

/// Whether process `pid` runs: an ended one whose object some handle still holds open does not.
fn running(pid: u32) -> bool {
    let Some(process) = open(pid) else {
        return false;
    };
    let mut code = 0u32;
    // SAFETY: the handle is open; `code` is a valid place to write.
    let read = unsafe { GetExitCodeProcess(HANDLE(process.as_raw_handle()), &mut code) };
    read.is_ok() && code == STILL_ACTIVE.0 as u32
}

/// Process `pid`, opened to be queried; none when it has ended or cannot be opened.
fn open(pid: u32) -> Option<OwnedHandle> {
    // SAFETY: no pointer is handed in; a failure (the process ended) is an error.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: OpenProcess succeeded: the handle is new and ours.
    Some(unsafe { OwnedHandle::from_raw_handle(process.0) })
}

/// `root` and the ids of the processes under it in `system`, each once.
pub(crate) fn tree(root: u32, system: &[Entry]) -> Vec<u32> {
    let mut found = vec![root];
    let mut next = 0;
    while let Some(&parent) = found.get(next) {
        for entry in system {
            // Pid 0 (the idle process) names itself as its parent.
            if entry.parent == parent && entry.pid != parent && !found.contains(&entry.pid) {
                found.push(entry.pid);
            }
        }
        next += 1;
    }
    found
}

/// The commit charge of process `pid`; nothing when it has ended or cannot be opened.
fn commit_of(pid: u32) -> u64 {
    let Some(process) = open(pid) else {
        return 0;
    };
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: the handle is open; the pointer and size describe `counters`, whose layout starts
    // with `PROCESS_MEMORY_COUNTERS`, as the call reads `cb` to know.
    let read = unsafe {
        GetProcessMemoryInfo(
            HANDLE(process.as_raw_handle()),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
    };
    match read {
        Ok(()) => counters.PrivateUsage as u64,
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pid: u32, parent: u32) -> Entry {
        Entry {
            pid,
            parent,
            name: format!("p{pid}.exe"),
        }
    }

    #[test]
    fn the_tree_is_the_root_and_everything_under_it_once() {
        let system = [
            entry(0, 0),
            entry(4, 0),
            entry(10, 4),
            entry(11, 10),
            entry(12, 11),
            entry(13, 10),
            entry(20, 4),
        ];
        assert_eq!(tree(10, &system), vec![10, 11, 13, 12]);
        assert_eq!(tree(20, &system), vec![20]);
        assert_eq!(tree(0, &system), vec![0, 4, 10, 20, 11, 13, 12]);
    }
}
