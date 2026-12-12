//! Per-run folders named by the process that owns them, and the sweep of those a dead process
//! left behind (wiki: Plugin sandbox › Programs).
//!
//! A program's home and temporary folders live under a `.papote-runs` folder, one per run,
//! named `<pid>-<n>`: the id of the process that made it (the plugin runner, or the server for
//! the core's commands) and a counter of that process. The owner removes the folder when the
//! run ends; when the owner crashes the folder stays. [`sweep`] removes those leftovers, and
//! only those:
//!
//! - a folder of **this process** is never touched: its runs are live or remove their own;
//! - a folder of **a process still running** is kept, so several runners or servers sharing a
//!   data folder never take each other's folders. A dead owner's id reused by another process
//!   only keeps a stale folder a while longer, never removes a live one;
//! - **anything else** in the folder (a name not `<pid>-<n>`, a file, a link) is left as is;
//! - a folder that cannot be removed (a file still locked on Windows) is reported in
//!   [`Swept::failed`] and skipped; the next sweep tries again.

use std::path::{Path, PathBuf};

/// The name of a new run folder of this process, the `n`th: `<pid>-<n>`. Every owner names
/// its folders through this, so [`sweep`] can tell whose they are.
pub fn run_folder_name(n: u64) -> String {
    format!("{}-{n}", std::process::id())
}

/// What one [`sweep`] did.
#[derive(Debug, Default)]
pub struct Swept {
    /// The leftover folders removed.
    pub removed: Vec<PathBuf>,
    /// The leftover folders that could not be removed, with why.
    pub failed: Vec<(PathBuf, std::io::Error)>,
}

/// Removes the run folders directly under `runs` whose owner is neither this process nor a
/// process still running. Blocking: call it off the async threads. A missing or unreadable
/// `runs` is an empty sweep (nothing to do, or nothing this can do).
pub fn sweep(runs: &Path) -> Swept {
    let mut swept = Swept::default();
    let Ok(entries) = std::fs::read_dir(runs) else {
        return swept;
    };
    let me = std::process::id();
    for entry in entries.flatten() {
        let Some(owner) = entry.file_name().to_str().and_then(owner_of) else {
            continue;
        };
        // Not following links: a link or a file under the name is not ours to remove.
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if owner == me || is_running(owner) {
            continue;
        }
        let path = entry.path();
        match std::fs::remove_dir_all(&path) {
            Ok(()) => swept.removed.push(path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => swept.failed.push((path, e)),
        }
    }
    swept
}

/// The owner's process id in a run folder's name `<pid>-<n>`, both decimal.
fn owner_of(name: &str) -> Option<u32> {
    let (pid, n) = name.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(pid) || !digits(n) {
        return None;
    }
    n.parse::<u64>().ok()?;
    pid.parse().ok()
}

/// Whether a process with id `pid` exists now. When the OS cannot say for sure (no right to
/// look at it), it counts as running: a sweep keeps a folder rather than risk a live one.
pub fn is_running(pid: u32) -> bool {
    imp::is_running(pid)
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    pub fn is_running(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        // SAFETY: OpenProcess takes no pointers; the handle it returns is closed below.
        #[allow(unsafe_code)] // reason: the Win32 API is unsafe to call.
        let opened = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
        let handle = match opened {
            Ok(h) => h,
            // No process with that id; any other refusal (access denied) means one exists.
            Err(e) => return e.code() != ERROR_INVALID_PARAMETER.to_hresult(),
        };
        let mut code = 0u32;
        // SAFETY: `handle` is open and `code` outlives the call.
        #[allow(unsafe_code)] // reason: the Win32 API is unsafe to call.
        let read = unsafe { GetExitCodeProcess(handle, &mut code) };
        // SAFETY: `handle` was opened above and is closed once.
        #[allow(unsafe_code)] // reason: the Win32 API is unsafe to call.
        let _ = unsafe { CloseHandle(handle) };
        // A process that ended with the code 259 looks alive: kept, the safe side.
        read.is_err() || code == STILL_ACTIVE.0 as u32
    }
}

#[cfg(unix)]
mod imp {
    pub fn is_running(pid: u32) -> bool {
        // Ids past i32 would name process groups to kill(); no process has them.
        let Ok(pid) = i32::try_from(pid) else {
            return false;
        };
        if pid <= 0 {
            return false;
        }
        // SAFETY: signal 0 sends nothing; kill only checks that the process exists.
        #[allow(unsafe_code)] // reason: libc calls are unsafe.
        let sent = unsafe { libc::kill(pid, 0) };
        // EPERM: it exists, owned by someone else.
        sent == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    /// No way to ask: everything counts as running, so nothing is swept.
    pub fn is_running(_pid: u32) -> bool {
        true
    }
}

#[cfg(test)]
#[path = "run_folders_tests.rs"]
mod tests;
