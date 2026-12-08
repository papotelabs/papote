//! The memory a process group holds on Unix: the sum of its members' resident set. Nothing
//! caps it here (see [`crate::Spec::memory_limit`]); the caller's readings are the cap.
//!
//! Linux reads `/proc` (each process's group in `stat`, its `VmRSS` in `status`); macOS asks
//! libproc for the group's members and each one's resident size. Elsewhere the reading is
//! refused as unsupported. A process that ends between the listing and its reading counts as
//! nothing.

use std::io;

/// The resident set of the processes of group `group`, in bytes.
#[cfg(target_os = "linux")]
pub(crate) fn of_group(group: libc::pid_t) -> io::Result<u64> {
    let mut total = 0u64;
    for entry in std::fs::read_dir("/proc")? {
        let Ok(entry) = entry else { continue };
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        if group_in_stat(&stat) != Some(group) {
            continue;
        }
        let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
            continue;
        };
        total += resident_kib(&status).unwrap_or(0).saturating_mul(1024);
    }
    Ok(total)
}

/// The process group in a `/proc/<pid>/stat` line: `pid (comm) state ppid pgrp …`, read after
/// the last `)` since the program's name may hold spaces and parentheses.
#[cfg(any(target_os = "linux", test))]
fn group_in_stat(stat: &str) -> Option<libc::pid_t> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(2)?.parse().ok()
}

/// The `VmRSS` of a `/proc/<pid>/status`, in KiB; none for a kernel thread, which has no
/// memory of its own.
#[cfg(any(target_os = "linux", test))]
fn resident_kib(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// libproc's `PROC_PGRP_ONLY` (`sys/proc_info.h`), which the `libc` crate does not name.
#[cfg(target_os = "macos")]
const PROC_PGRP_ONLY: u32 = 2;

/// The resident set of the processes of group `group`, in bytes.
#[cfg(target_os = "macos")]
pub(crate) fn of_group(group: libc::pid_t) -> io::Result<u64> {
    let typeinfo = u32::try_from(group).map_err(io::Error::other)?;
    let mut room = 64usize;
    let members = loop {
        let mut pids: Vec<libc::pid_t> = vec![0; room];
        let bytes =
            libc::c_int::try_from(room * size_of::<libc::pid_t>()).map_err(io::Error::other)?;
        // SAFETY: the buffer holds `bytes` writable bytes and outlives the call.
        let filled = unsafe {
            libc::proc_listpids(PROC_PGRP_ONLY, typeinfo, pids.as_mut_ptr().cast(), bytes)
        };
        if filled < 0 {
            return Err(io::Error::last_os_error());
        }
        let count = usize::try_from(filled).map_err(io::Error::other)? / size_of::<libc::pid_t>();
        if count < room {
            pids.truncate(count);
            break pids;
        }
        // Full: there may be more than there was room for.
        room *= 2;
    };
    let size = libc::c_int::try_from(size_of::<libc::proc_taskinfo>()).map_err(io::Error::other)?;
    let mut total = 0u64;
    for pid in members.into_iter().filter(|p| *p > 0) {
        // SAFETY: `proc_taskinfo` is plain integers: all zeroes is a valid value.
        let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
        // SAFETY: the pointer and size describe `info`, which outlives the call.
        let got = unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, (&raw mut info).cast(), size)
        };
        if got == size {
            total += info.pti_resident_size;
        }
    }
    Ok(total)
}

/// Neither Linux nor macOS: no reading.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn of_group(_group: libc::pid_t) -> io::Result<u64> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the memory of a process group is read on Linux and macOS only",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_group_is_read_after_the_programs_name() {
        let stat = "4242 (my (odd) prog) S 1 4240 4240 0 -1 4194560 100 0";
        assert_eq!(group_in_stat(stat), Some(4240));
        assert_eq!(group_in_stat("no name here"), None);
    }

    #[test]
    fn the_resident_set_is_read_in_kib() {
        let status = "Name:\tnode\nVmPeak:\t  900 kB\nVmRSS:\t  51200 kB\nThreads:\t7\n";
        assert_eq!(resident_kib(status), Some(51_200));
        assert_eq!(resident_kib("Name:\tkthreadd\nThreads:\t1\n"), None);
    }
}
