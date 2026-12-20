//! What Windows says of a window's placement: whether it is maximised and its normal
//! rectangle, in every state (normal, maximised, minimised); and setting that rectangle.
//!
//! tauri's own getters cannot tell the restore rectangle of a maximised window, and tao's
//! maximised flag is still the old one when the move of a maximise is reported. Here
//! `GetWindowPlacement` answers both at once ([`seen`]):
//! - `showCmd` says maximised; for a minimised window, `WPF_RESTORETOMAXIMIZED` says what it
//!   goes back to.
//! - `rcNormalPosition` is the restore rectangle, in workspace coordinates: screen coordinates
//!   less what the taskbar takes at the left and top of that rectangle's monitor, added back
//!   here.
//! - For a window shown normal, `GetWindowRect` is used instead: snapped to a side of the
//!   screen, a window still counts as normal and its restore rectangle is the one from before
//!   the snap, not where the person left it.
//!
//! The rectangles are the window with its frame; the size inside the frame is that less the
//! frame Windows gives a window of this style at its DPI (`AdjustWindowRectExForDpi`), which
//! works minimised too, when the client area cannot be measured.
//!
//! [`settle`] is the way back, `SetWindowPlacement`: it gives a window just built the exact
//! rectangle that was saved, where tao's builder is only close. tao (0.37) leaves the place to
//! the system when the corner is on no monitor (a window left partly off the left or top edge),
//! and sizes the frame for the primary monitor's DPI, so on a monitor of another scale each
//! start would open the window a few pixels smaller or larger than it was closed.

use crate::window_memory::{NormalRect, Seen};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetMenu, GetWindowLongW, GetWindowPlacement, GetWindowRect,
    IsWindowVisible, SW_HIDE, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWNA, SW_SHOWNORMAL,
    SetWindowPlacement, WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
    WS_EX_TOOLWINDOW, WS_MAXIMIZE, WS_MINIMIZE,
};

/// What the calls answered, before any reading of it.
#[derive(Debug, Clone, Copy)]
struct Raw {
    /// `WINDOWPLACEMENT::showCmd`.
    show: u32,
    /// `WPF_RESTORETOMAXIMIZED` is among the placement's flags.
    restores_maximized: bool,
    /// `rcNormalPosition`, in workspace coordinates.
    restore: RECT,
    /// `GetWindowRect`, in screen coordinates, when it answered.
    window: Option<RECT>,
    /// What to add to the restore rectangle's workspace coordinates to get screen coordinates.
    work_offset: (i32, i32),
    /// How much wider and higher the window is than what is inside its frame.
    frame: (i32, i32),
}

impl Raw {
    /// The window's normal rectangle with its frame, in screen coordinates.
    fn outer(&self) -> RECT {
        match self.window {
            Some(window) if self.show == SW_SHOWNORMAL.0 as u32 => window,
            _ => shifted(self.restore, self.work_offset),
        }
    }
}

/// `rect` moved by `by`.
fn shifted(rect: RECT, by: (i32, i32)) -> RECT {
    RECT {
        left: rect.left.saturating_add(by.0),
        top: rect.top.saturating_add(by.1),
        right: rect.right.saturating_add(by.0),
        bottom: rect.bottom.saturating_add(by.1),
    }
}

/// What window `hwnd` looks like now; none when Windows would not say. Called on the window's
/// thread.
pub(crate) fn seen(hwnd: HWND) -> Option<Seen> {
    Some(read(&raw(hwnd)?))
}

/// Makes `normal` the normal rectangle of window `hwnd`, exactly: where and how large it is
/// when it is not maximised, where un-maximising takes it when it is. Changes neither its
/// state, nor whether it is shown, nor which window is in front. Called on the window's thread.
pub(crate) fn settle(hwnd: HWND, normal: NormalRect) {
    // Twice at most: moved to a monitor of another scale, the window is resized by tao for its
    // new DPI and its frame changes; the second pass gives it its size back.
    for _ in 0..2 {
        if !settle_once(hwnd, normal) {
            break;
        }
    }
}

/// One pass of [`settle`]; true when the rectangle had to be set and was.
fn settle_once(hwnd: HWND, normal: NormalRect) -> bool {
    let Some(raw) = raw(hwnd) else {
        return false;
    };
    match with_frame(normal, raw.frame) {
        Some(wanted) if wanted != raw.outer() => set(hwnd, wanted),
        _ => false,
    }
}

/// Reads the answers: the maximised state and the normal rectangle (none when the frame leaves
/// nothing inside it, as for a window that is no top-level window with a size).
fn read(raw: &Raw) -> Seen {
    let minimized = raw.show == SW_SHOWMINIMIZED.0 as u32;
    let maximized = raw.show == SW_SHOWMAXIMIZED.0 as u32 || (minimized && raw.restores_maximized);
    let outer = raw.outer();
    let inside = |from: i32, to: i32, frame: i32| {
        u32::try_from(i64::from(to) - i64::from(from) - i64::from(frame)).ok()
    };
    let normal = inside(outer.left, outer.right, raw.frame.0)
        .zip(inside(outer.top, outer.bottom, raw.frame.1))
        .and_then(|(width, height)| NormalRect::new(outer.left, outer.top, width, height));
    Seen { maximized, normal }
}

/// The rectangle of a window whose inside is `normal`, with a frame of `frame`: the way back
/// from [`read`]. None for numbers no window has.
fn with_frame(normal: NormalRect, frame: (i32, i32)) -> Option<RECT> {
    let far = |from: i32, inside: u32, frame: i32| {
        i32::try_from(i64::from(from) + i64::from(inside) + i64::from(frame)).ok()
    };
    Some(RECT {
        left: normal.x,
        top: normal.y,
        right: far(normal.x, normal.width, frame.0)?,
        bottom: far(normal.y, normal.height, frame.1)?,
    })
}

/// Asks Windows about `hwnd`; none when it has no placement (not a window any more).
fn raw(hwnd: HWND) -> Option<Raw> {
    let mut placement = empty_placement();
    let mut window = RECT::default();
    let mut frame = RECT::default();
    // SAFETY: plain queries on a window handle, valid for any value (a dead handle makes them
    // fail); every pointer is to a local that outlives its call, with its size set where the
    // call asks for it.
    #[allow(unsafe_code)] // reason: Win32 calls; tauri does not give the restore rectangle.
    unsafe {
        GetWindowPlacement(hwnd, &mut placement).ok()?;
        let window = GetWindowRect(hwnd, &mut window).is_ok().then_some(window);
        // The frame of the window when normal: the state bits change nothing Windows should
        // count here, and are left out so it cannot.
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32 & !(WS_MAXIMIZE.0 | WS_MINIMIZE.0);
        AdjustWindowRectExForDpi(
            &mut frame,
            WINDOW_STYLE(style),
            !GetMenu(hwnd).0.is_null(),
            ex_style(hwnd),
            GetDpiForWindow(hwnd),
        )
        .ok()?;
        Some(Raw {
            show: placement.showCmd,
            restores_maximized: placement.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0,
            restore: placement.rcNormalPosition,
            window,
            work_offset: work_offset(hwnd, &placement.rcNormalPosition),
            frame: (frame.right - frame.left, frame.bottom - frame.top),
        })
    }
}

/// Gives window `hwnd` the normal rectangle `wanted` (with its frame, in screen coordinates);
/// true when Windows took it.
fn set(hwnd: HWND, wanted: RECT) -> bool {
    let mut placement = empty_placement();
    let offset = work_offset(hwnd, &wanted);
    // SAFETY: as in `raw`; the placement given back is the one just read, with its rectangle
    // and show command changed.
    #[allow(unsafe_code)] // reason: Win32 calls; tauri cannot set the restore rectangle.
    unsafe {
        if GetWindowPlacement(hwnd, &mut placement).is_err() {
            return false;
        }
        let back = (offset.0.saturating_neg(), offset.1.saturating_neg());
        placement.rcNormalPosition = shifted(wanted, back);
        // Neither command changes the state or activates: a maximised window stays so, a
        // hidden one stays hidden.
        let show = if IsWindowVisible(hwnd).as_bool() {
            SW_SHOWNA
        } else {
            SW_HIDE
        };
        placement.showCmd = show.0 as u32;
        SetWindowPlacement(hwnd, &placement).is_ok()
    }
}

fn empty_placement() -> WINDOWPLACEMENT {
    WINDOWPLACEMENT {
        length: u32::try_from(size_of::<WINDOWPLACEMENT>()).unwrap_or_default(),
        ..Default::default()
    }
}

fn ex_style(hwnd: HWND) -> WINDOW_EX_STYLE {
    // SAFETY: a query on a window handle, valid for any value.
    #[allow(unsafe_code)] // reason: Win32 call.
    WINDOW_EX_STYLE(unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32)
}

/// What to add to the workspace coordinates of `rect`, a normal rectangle of window `hwnd`, to
/// get screen coordinates: how far the work area of its monitor starts from the monitor's
/// corner (the monitor Windows itself takes for this; the primary one when `rect` is on none).
/// Nothing for a tool window, whose placement is in screen coordinates.
fn work_offset(hwnd: HWND, rect: &RECT) -> (i32, i32) {
    if ex_style(hwnd).contains(WS_EX_TOOLWINDOW) {
        return (0, 0);
    }
    let mut info = MONITORINFO {
        cbSize: u32::try_from(size_of::<MONITORINFO>()).unwrap_or_default(),
        ..Default::default()
    };
    // SAFETY: `rect` and `info` outlive the calls, and `info` has its size set.
    #[allow(unsafe_code)] // reason: Win32 calls.
    let known = unsafe {
        let monitor = MonitorFromRect(rect, MONITOR_DEFAULTTOPRIMARY);
        GetMonitorInfoW(monitor, &mut info).as_bool()
    };
    if known {
        (
            info.rcWork.left - info.rcMonitor.left,
            info.rcWork.top - info.rcMonitor.top,
        )
    } else {
        (0, 0)
    }
}

#[cfg(test)]
#[path = "window_placement_tests.rs"]
mod tests;
