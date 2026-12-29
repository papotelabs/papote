//! What runs in front of a terminal's program on Windows: the processes of its Job object
//! other than the program itself.
//!
//! A console has no foreground process group: every process of the tree shares the console,
//! so "in front" is "in the job and not the program". The job holds the whole tree (the
//! program is put in it before it runs), and nothing else: the console host is not in it.
//!
//! **Launchers.** Some shells are a launcher that starts the real shell and waits for it: Git
//! for Windows' `bin\bash.exe` runs `usr\bin\bash.exe` (*verified* 2026-12-04 by
//! `pty_front_tests`). The only child of the program, when it has the program's file name,
//! counts as the program; one level only.
//!
//! **Start-up.** What a shell runs while it starts is in front while it runs: Git Bash's login
//! profile and prompt fork `bash.exe` subshells of the real shell and run `git.exe`, for under
//! a second here and longer on a slow machine (*verified* 2026-12-24). Its job holds them, and
//! they are its children, not a launcher's: they count, as a program the person typed would.
//!
//! **Helpers.** A console host in the job (`conhost.exe`, `OpenConsole.exe`) serves another
//! process of it and is never what the person would stop; `wsl.exe` keeps `wslhost.exe` and a
//! `conhost.exe` in its job for as long as it runs (*verified* 2026-12-04). They are not
//! programs in front.
//!
//! **Not seen.** A WSL profile's Linux programs are not Windows processes, and a shell's own
//! commands (PowerShell's cmdlets such as `Start-Sleep`, cmd's `pause`) run in the shell's
//! process: none of them shows here. An empty answer is therefore no proof of idleness on
//! Windows: the terminal session's busy check (`papote-terminal`'s `Busy`) then reads the
//! screen for a prompt.

use super::raw;
use crate::pty::ForegroundProcess;
use std::collections::HashSet;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Weak;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::JobObjects::{
    JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList, QueryInformationJobObject,
};

/// Ids the first query of a job has room for; a job with more is asked again with room for all.
const FIRST_ROOM: usize = 64;

/// Processes of a job that serve the others and are never a program in front.
const HELPERS: [&str; 3] = ["conhost.exe", "OpenConsole.exe", "wslhost.exe"];

/// Looks into a terminal's job, without keeping it open.
#[derive(Debug, Clone)]
pub(crate) struct Probe {
    job: Weak<OwnedHandle>,
    pid: u32,
}

/// A process of the system, as a snapshot lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) pid: u32,
    pub(crate) parent: u32,
    pub(crate) name: String,
}

impl Probe {
    pub(crate) fn new(job: Weak<OwnedHandle>, pid: u32) -> Self {
        Self { job, pid }
    }

    /// The processes in front of the program; none once the terminal is gone. The job is held
    /// open for the query only (a few milliseconds): a drop of the terminal meanwhile kills
    /// the tree when the query ends.
    pub(crate) fn foreground(&self) -> io::Result<Vec<ForegroundProcess>> {
        let Some(job) = self.job.upgrade() else {
            return Ok(Vec::new());
        };
        let members = job_members(&job)?;
        drop(job);
        if members.is_empty() {
            return Ok(Vec::new());
        }
        Ok(in_front(self.pid, &members, &processes()?))
    }
}

/// The ids of the processes in `job`, in the job's order.
pub(super) fn job_members(job: &OwnedHandle) -> io::Result<Vec<u32>> {
    let mut room = FIRST_ROOM;
    loop {
        // The list's header (two `u32`) takes one `usize` on 64-bit and two on 32-bit; a
        // `usize` buffer keeps the ids aligned.
        let header = size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() / size_of::<usize>();
        let mut buffer = vec![0usize; header + room];
        let bytes = u32::try_from(buffer.len() * size_of::<usize>()).map_err(io::Error::other)?;
        // SAFETY: the job handle is open (held by the caller); the pointer and size describe
        // `buffer`, which is aligned for the list and outlives the call.
        let asked = unsafe {
            QueryInformationJobObject(
                Some(HANDLE(raw(job))),
                JobObjectBasicProcessIdList,
                buffer.as_mut_ptr().cast(),
                bytes,
                None,
            )
        };
        // SAFETY: the buffer starts with the list's header, written by the call or zeroed.
        let list = unsafe { &*buffer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() };
        let assigned = list.NumberOfAssignedProcesses as usize;
        if asked.is_err() && assigned <= room {
            asked?;
        }
        if assigned > room {
            // More joined than there was room for: ask again, with room for some more.
            room = assigned + 16;
            continue;
        }
        let listed = (list.NumberOfProcessIdsInList as usize).min(room);
        let start = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList)
            / size_of::<usize>();
        return Ok(buffer[start..start + listed]
            .iter()
            .filter_map(|pid| u32::try_from(*pid).ok())
            .collect());
    }
}

/// Every process of the system with its parent and file name.
pub(super) fn processes() -> io::Result<Vec<Entry>> {
    // SAFETY: a snapshot of every process; the handle is closed by the `OwnedHandle`.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }?;
    // SAFETY: the call succeeded: the handle is new and ours.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
    let snap = HANDLE(snapshot.as_raw_handle());
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    // SAFETY: the snapshot is open and `entry` is sized as the call asks.
    let mut more = unsafe { Process32FirstW(snap, &mut entry) }.is_ok();
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(entry.szExeFile.len());
        found.push(Entry {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&entry.szExeFile[..len]),
        });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snap, &mut entry) }.is_ok();
    }
    Ok(found)
}

/// The job's processes that are not the program `root` or a launcher's real shell, in the
/// job's order. A member missing from the snapshot (it ended between the two queries) is left
/// out.
pub(crate) fn in_front(root: u32, members: &[u32], system: &[Entry]) -> Vec<ForegroundProcess> {
    let in_job: Vec<&Entry> = members
        .iter()
        .filter_map(|pid| system.iter().find(|e| e.pid == *pid))
        .collect();
    let mut program: HashSet<u32> = HashSet::from([root]);
    // One level only: a shell typed at the prompt (`bash` in bash) is a program in front.
    if let Some(shell) = in_job.iter().find(|e| e.pid == root) {
        let mut children = in_job.iter().filter(|e| e.parent == root);
        if let (Some(only), None) = (children.next(), children.next())
            && only.name.eq_ignore_ascii_case(&shell.name)
        {
            program.insert(only.pid);
        }
    }
    in_job
        .into_iter()
        .filter(|e| !program.contains(&e.pid))
        .filter(|e| !HELPERS.iter().any(|h| e.name.eq_ignore_ascii_case(h)))
        .map(|e| ForegroundProcess {
            pid: e.pid,
            name: Some(e.name.clone()),
        })
        .collect()
}

#[cfg(test)]
#[path = "pty_front_tests.rs"]
mod tests;
