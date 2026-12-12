//! Says how a close of the main window arrived, for the `close requested` line of `papote.log`.
//!
//! The app has closed itself with nobody seeming to close it. tao turns any `WM_CLOSE` into
//! `CloseRequested` and the log could not say who sent it. Here the main window is subclassed
//! (on top of tao's own subclass, so this one sees each message first) to note, without
//! changing what happens:
//! - `WM_SYSCOMMAND` / `SC_CLOSE`: what a person's close is (the ✕, Alt+F4, the window menu,
//!   the taskbar's "Close window"); Windows' default handling then sends `WM_CLOSE` from
//!   inside it. Its `lParam` tells the mouse from a keyboard accelerator.
//! - `WM_CLOSE`: whether it came inside that system close, or alone (another program posting
//!   it, as `taskkill` without `/F` does); how it was delivered (`InSendMessageEx`); the
//!   foreground window's process at that moment; the window's visibility and focus.
//!
//! [`take`] hands the last observation to the `CloseRequested` handler as one sentence. Diagnostics
//! only: every message goes on to tao unchanged.

use anyhow::Context;
use std::sync::Mutex;
use std::time::Instant;
use tauri::WebviewWindow;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, ISMEX_CALLBACK, ISMEX_NOTIFY, ISMEX_REPLIED,
    ISMEX_SEND, InSendMessageEx, IsIconic, IsWindowVisible, SC_CLOSE, WM_CLOSE, WM_NCDESTROY,
    WM_SYSCOMMAND,
};
use windows::core::PWSTR;

/// This subclass's id on the window (any value unique among the window's subclasses).
const SUBCLASS_ID: usize = 0x5041_504f; // "PAPO"

/// How long before `WM_CLOSE` a system close not around it is still worth naming.
const RECENT_MS: u128 = 5_000;

/// How a `WM_SYSCOMMAND` / `SC_CLOSE` was chosen, read from its `lParam`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Via {
    /// High word -1: a system accelerator, Alt+F4.
    Accelerator,
    /// `lParam` 0: the window menu by keyboard (Alt+Space, C), or a sender that gave no
    /// position (a program, perhaps the taskbar).
    NoPosition,
    /// The cursor's screen position: chosen with the mouse (the ✕, a menu clicked).
    Mouse { x: i16, y: i16 },
}

impl Via {
    pub(crate) fn from_lparam(lparam: isize) -> Self {
        let low = (lparam & 0xffff) as u16 as i16;
        let high = ((lparam >> 16) & 0xffff) as u16 as i16;
        match (low, high) {
            (_, -1) => Via::Accelerator,
            (0, 0) => Via::NoPosition,
            (x, y) => Via::Mouse { x, y },
        }
    }
}

/// A system close seen on the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SystemClose {
    pub via: Via,
    /// `InSendMessageEx` when it arrived.
    pub delivery: u32,
}

/// Where the `WM_CLOSE` came from, relative to a system close.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Cause {
    /// Sent by Windows from inside the handling of this system close.
    SystemClose(SystemClose),
    /// After a system close that had already returned, `ms` earlier.
    AfterSystemClose { close: SystemClose, ms: u128 },
    /// With no system close before it.
    Outside,
}

/// The foreground window when `WM_CLOSE` arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Foreground {
    None,
    Ours,
    Other { pid: u32, exe: Option<String> },
}

/// What was seen when `WM_CLOSE` arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Observed {
    pub cause: Cause,
    /// `InSendMessageEx` for the `WM_CLOSE` itself.
    pub delivery: u32,
    pub foreground: Foreground,
    pub visible: bool,
    pub minimized: bool,
    /// The keyboard focus is in this thread's windows (the window or its webview).
    pub focused: bool,
    /// Milliseconds between `WM_CLOSE` and the `CloseRequested` line.
    pub age_ms: u128,
}

/// How a message reached the window procedure, from `InSendMessageEx`'s flags.
pub(crate) fn delivery(flags: u32) -> String {
    let how = if flags & ISMEX_NOTIFY != 0 {
        "sent by SendNotifyMessage from another thread or process"
    } else if flags & ISMEX_CALLBACK != 0 {
        "sent by SendMessageCallback from another thread or process"
    } else if flags & ISMEX_SEND != 0 {
        "sent from another thread or process"
    } else {
        "posted, or sent from the window's own thread"
    };
    if flags & ISMEX_REPLIED != 0 {
        format!("{how}, already replied to")
    } else {
        how.to_owned()
    }
}

fn system_close(close: &SystemClose) -> String {
    let via = match close.via {
        Via::Accelerator => "keyboard, Alt+F4".to_owned(),
        Via::NoPosition => "no position: window menu by keyboard, or sent by a program".to_owned(),
        Via::Mouse { x, y } => format!("mouse at ({x}, {y})"),
    };
    format!("system close: {via}; SC_CLOSE {}", delivery(close.delivery))
}

/// The sentence in the brackets of `close requested (…)`; `None` when the hook saw no
/// `WM_CLOSE`.
pub(crate) fn describe(observed: Option<&Observed>) -> String {
    let Some(o) = observed else {
        return "no WM_CLOSE seen by the close hook".to_owned();
    };
    let cause = match &o.cause {
        Cause::SystemClose(close) => system_close(close),
        Cause::AfterSystemClose { close, ms } => {
            format!(
                "WM_CLOSE {ms} ms after a system close that had returned ({})",
                system_close(close)
            )
        }
        Cause::Outside => "WM_CLOSE from outside, no system command".to_owned(),
    };
    let foreground = match &o.foreground {
        Foreground::None => "no foreground window".to_owned(),
        Foreground::Ours => "foreground: this window".to_owned(),
        Foreground::Other { pid, exe } => format!(
            "foreground: {} (pid {pid})",
            exe.as_deref().unwrap_or("unknown process")
        ),
    };
    let state = format!(
        "window {}{}, {}",
        if o.visible { "visible" } else { "hidden" },
        if o.minimized { " and minimized" } else { "" },
        if o.focused { "focused" } else { "not focused" }
    );
    let age = if o.age_ms >= 1_000 {
        format!("; seen {} ms before this line", o.age_ms)
    } else {
        String::new()
    };
    format!(
        "{cause}; WM_CLOSE {}; {foreground}; {state}{age}",
        delivery(o.delivery)
    )
}

/// What the hook keeps between messages. Only the window's thread writes it.
struct State {
    /// The system close being handled now (`WM_CLOSE` arriving meanwhile came from it).
    inside: Option<SystemClose>,
    /// The last system close, and when it returned.
    last: Option<(SystemClose, Instant)>,
    /// The last `WM_CLOSE`, waiting for its `CloseRequested` line.
    seen: Option<(Observed, Instant)>,
}

impl State {
    /// Where a `WM_CLOSE` arriving now comes from: the system close being handled, one that
    /// returned at most [`RECENT_MS`] ago, or neither.
    fn cause(&self) -> Cause {
        match (&self.inside, &self.last) {
            (Some(close), _) => Cause::SystemClose(close.clone()),
            (None, Some((close, at))) if at.elapsed().as_millis() <= RECENT_MS => {
                Cause::AfterSystemClose {
                    close: close.clone(),
                    ms: at.elapsed().as_millis(),
                }
            }
            _ => Cause::Outside,
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State {
    inside: None,
    last: None,
    seen: None,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The last `WM_CLOSE` the hook saw, described, and forgotten. Called by the `CloseRequested`
/// handler of the main window.
pub(crate) fn take() -> String {
    let seen = state().seen.take().map(|(mut observed, at)| {
        observed.age_ms = at.elapsed().as_millis();
        observed
    });
    describe(seen.as_ref())
}

/// Puts the hook on the main window. Called once, on the main thread, after the window is
/// built (so after tao's subclass, and this one runs first).
pub(crate) fn install(window: &WebviewWindow) -> anyhow::Result<()> {
    // tauri's HWND comes from another `windows` version: pass the raw handle across.
    subclass(HWND(window.hwnd().context("reading the window handle")?.0))
}

/// Puts the hook on the window `hwnd`, which must be live and of the calling thread.
fn subclass(hwnd: HWND) -> anyhow::Result<()> {
    // SAFETY: `hwnd` is the live main window, on its own thread; `hook` is a `'static` fn that
    // passes every message on, and removes itself at WM_NCDESTROY as the API asks.
    #[allow(unsafe_code)] // reason: Win32 subclassing; tao exposes no window procedure hook.
    let done = unsafe { SetWindowSubclass(hwnd, Some(hook), SUBCLASS_ID, 0) };
    anyhow::ensure!(done.as_bool(), "SetWindowSubclass failed");
    Ok(())
}

#[allow(unsafe_code)] // reason: a window procedure is an `unsafe extern "system"` fn.
unsafe extern "system" fn hook(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_SYSCOMMAND if (wparam.0 as u32 & 0xfff0) == SC_CLOSE => {
            let close = SystemClose {
                via: Via::from_lparam(lparam.0),
                // SAFETY: no arguments; called from a window procedure, as it must be.
                delivery: unsafe { InSendMessageEx(None) },
            };
            state().inside = Some(close.clone());
            // SAFETY: the arguments are this call's own, passed on unchanged.
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            let mut s = state();
            s.inside = None;
            s.last = Some((close, Instant::now()));
            result
        }
        WM_CLOSE => {
            // SAFETY: as above; `hwnd` is the live window this procedure is called for.
            let observed = unsafe { observe(hwnd) };
            state().seen = Some((observed, Instant::now()));
            // SAFETY: as above.
            unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
        }
        WM_NCDESTROY => {
            // SAFETY: as above; removing the subclass at WM_NCDESTROY is what the API asks.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(hook), SUBCLASS_ID);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
        }
        // SAFETY: as above.
        _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
    }
}

/// What is true at a `WM_CLOSE`. Must be called from the window procedure of `hwnd`.
#[allow(unsafe_code)] // reason: Win32 calls.
unsafe fn observe(hwnd: HWND) -> Observed {
    let cause = state().cause();
    // SAFETY: plain queries on window handles and this thread's state.
    unsafe {
        let front = GetForegroundWindow();
        let foreground = if front.0.is_null() {
            Foreground::None
        } else if front == hwnd {
            Foreground::Ours
        } else {
            let mut pid = 0u32;
            GetWindowThreadProcessId(front, Some(&mut pid));
            Foreground::Other {
                pid,
                exe: exe_name(pid),
            }
        };
        Observed {
            cause,
            delivery: InSendMessageEx(None),
            foreground,
            visible: IsWindowVisible(hwnd).as_bool(),
            minimized: IsIconic(hwnd).as_bool(),
            focused: !GetFocus().0.is_null(),
            age_ms: 0,
        }
    }
}

/// The file name of process `pid`'s executable, when it may be read.
fn exe_name(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the handle is closed before returning; `buf` outlives the call and `len` holds
    // its size in u16s, as the API asks.
    #[allow(unsafe_code)] // reason: Win32 calls.
    let read = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        read
    };
    read.ok()?;
    Some(file_name(&String::from_utf16_lossy(
        buf.get(..len as usize)?,
    )))
}

/// The last part of a path, `\` or `/`-separated.
fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_owned()
}

#[cfg(test)]
#[path = "close_source_tests.rs"]
mod tests;
