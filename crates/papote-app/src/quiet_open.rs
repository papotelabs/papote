//! Keeps the main window from taking the focus when it opens maximised.
//!
//! `focused(false)` is not enough on Windows: tao shows the window with `SW_SHOWNOACTIVATE`,
//! then maximises it with `SW_MAXIMIZE` (tao 0.37 `window_state.rs`), and that call activates
//! the window. Win32 has no "maximise without activating" show command, and faking one by
//! setting `WS_MAXIMIZE` and sizing the window by hand would leave a wrong restore rectangle. So
//! the window is maximised the normal way, and if that put it in front, the window that was in
//! front before goes back there. The taskbar button still flashes.
//!
//! The window opens maximised only when it was left so (`window_keeper`). Opened at its
//! remembered size instead, `SW_SHOWNOACTIVATE` is all tao does and the window stays behind:
//! [`give_back`] then finds it did not take the foreground and does nothing.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

/// The window in front now, to hand to [`give_back`] after the main window is built.
pub fn foreground() -> HWND {
    // SAFETY: no arguments; returns a handle or null.
    #[allow(unsafe_code)] // reason: Win32 call.
    unsafe {
        GetForegroundWindow()
    }
}

/// Puts `previous` back in front if `ours` took the foreground while opening. Does nothing
/// when no window was in front before, or when `ours` did not take it (so it never steals
/// focus itself). The call is allowed: the process owning the foreground may give it away.
pub fn give_back(previous: HWND, ours: HWND) {
    if previous.0.is_null() || previous == ours {
        return;
    }
    // SAFETY: both are plain handles; a window destroyed meanwhile only makes the call fail.
    #[allow(unsafe_code)] // reason: Win32 calls.
    unsafe {
        if GetForegroundWindow() == ours {
            let _ = SetForegroundWindow(previous);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_given_back_without_a_window_before_or_when_ours_is_not_in_front() {
        let front = foreground();
        // No window before, or the same window: nothing to give back.
        give_back(HWND(std::ptr::null_mut()), front);
        give_back(front, front);
        // A handle that is no window is never in front, so nothing moves.
        let none = HWND(std::ptr::dangling_mut());
        give_back(front, none);
        give_back(none, HWND(std::ptr::null_mut()));
        assert_eq!(foreground(), front, "the foreground did not change");
    }
}
