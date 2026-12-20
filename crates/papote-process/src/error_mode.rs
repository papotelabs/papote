//! Windows' modal "hard error" boxes, off for Papote and every program it starts.

/// Asks Windows not to show its modal "hard error" boxes for this process: "The application
/// was unable to start correctly (0xc0000142)", "There is no disk in the drive", the crash box.
///
/// Why here: a child inherits the error mode unless it is created with
/// `CREATE_DEFAULT_ERROR_MODE`, which no spawn of this crate passes (`child.rs`,
/// `windows/mod.rs`, `windows/pty.rs`). So once a binary calls this, every program Papote
/// starts, and every program those start (an agent's CLI, `cargo test`, a terminal's shell),
/// reports such a failure to its parent as an exit code, rather than as a box on the person's
/// screen that blocks the child until someone closes it.
///
/// Call it first thing in a binary's `main`, before any child starts: the mode is process-wide,
/// and a child takes the mode of the moment it is created. The bits already set are kept. A no-op off Windows.
pub fn quiet_error_boxes() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Diagnostics::Debug::{
            GetErrorMode, SetErrorMode, THREAD_ERROR_MODE,
        };
        // SAFETY: both calls only read and write the process's error mode, a plain flag word;
        // no pointer or handle is involved.
        unsafe {
            let current = GetErrorMode();
            SetErrorMode(THREAD_ERROR_MODE(current | QUIET.0));
        }
    }
}

/// The bits [`quiet_error_boxes`] sets: no critical-error box, no crash box, no box for a file
/// not found when opening.
#[cfg(windows)]
const QUIET: windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE = {
    use windows::Win32::System::Diagnostics::Debug::{
        SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, THREAD_ERROR_MODE,
    };
    THREAD_ERROR_MODE(SEM_FAILCRITICALERRORS.0 | SEM_NOGPFAULTERRORBOX.0 | SEM_NOOPENFILEERRORBOX.0)
};

#[cfg(all(test, windows))]
mod tests {
    use super::{QUIET, quiet_error_boxes};
    use std::sync::{Mutex, MutexGuard};
    use windows::Win32::System::Diagnostics::Debug::GetErrorMode;

    /// The error mode is one word for the whole process, and both `quiet_error_boxes` and the
    /// test below read it then write it back: two tests run alongside could each write a value
    /// read before the other's write, and so clear the other's bit. Each test holds this.
    static MODE: Mutex<()> = Mutex::new(());

    fn hold_mode() -> MutexGuard<'static, ()> {
        MODE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn the_three_bits_are_set_afterwards() {
        let _mode = hold_mode();
        quiet_error_boxes();
        // SAFETY: reads the process's error mode, a plain flag word.
        let mode = unsafe { GetErrorMode() };
        assert_eq!(mode & QUIET.0, QUIET.0, "error mode {mode:#x}");
    }

    #[test]
    fn a_bit_already_set_is_kept() {
        use windows::Win32::System::Diagnostics::Debug::{
            SEM_NOALIGNMENTFAULTEXCEPT, SetErrorMode, THREAD_ERROR_MODE,
        };
        let _mode = hold_mode();
        // SAFETY: as above. The alignment bit is harmless on x64 and ARM64; OR-ed in, so the
        // other bits stay as they were.
        unsafe {
            SetErrorMode(THREAD_ERROR_MODE(
                GetErrorMode() | SEM_NOALIGNMENTFAULTEXCEPT.0,
            ));
        }
        quiet_error_boxes();
        // SAFETY: as above.
        let mode = unsafe { GetErrorMode() };
        assert_ne!(
            mode & SEM_NOALIGNMENTFAULTEXCEPT.0,
            0,
            "error mode {mode:#x}"
        );
        assert_eq!(mode & QUIET.0, QUIET.0, "error mode {mode:#x}");
    }
}
