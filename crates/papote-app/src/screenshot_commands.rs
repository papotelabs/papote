//! The Screenshot plugin's host commands (wiki: Screenshot plugin, "4. Host capabilities in the
//! app"): `capture_screen`, `take_capture` and `global_key_set`, and the handler of a
//! system-wide key. In the app, not the sidecar: the screen and the keyboard belong to the
//! machine the person looks at, which a remote backend could not reach.
//!
//! The pixels go to the webview only, by handle ([`crate::capture_store`]). A system-wide press
//! captures the screen **first**, so the picture shows what the person was looking at, then
//! brings the main window to the front (restored if minimised), then emits [`GLOBAL_KEY_EVENT`]
//! to it. Like `launch`, the commands answer the main window only.
//!
//! Only the installed Papote takes system-wide keys: a dev build answers `taken` and leaves
//! them to it ([`crate::flavour::Flavour::takes_system_keys`]).

use crate::MAIN;
use crate::capture_store::{CaptureHandle, Captures, EXPIRY};
use crate::flavour::Flavour;
use crate::global_keys::{
    GlobalKeyAnswer, GlobalKeys, LeftToTheRelease, RegisterFailure, Registrar,
};
use crate::main_window;
use crate::screen_capture::{CaptureFailure, Shot, capture_cursor_monitor};
use serde::Serialize;
use std::time::Instant;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, Webview};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use ts_rs::TS;

/// The event a system-wide press sends the main window, with a [`GlobalKeyEvent`].
pub(crate) const GLOBAL_KEY_EVENT: &str = "global-key";

/// A capture held for the shell: its handle, and its size so the veil can be laid out before
/// the PNG arrives.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct CaptureInfo {
    /// Pass to `take_capture`, or as `ui-capture`'s `handle`. Good once, for 30 s.
    pub handle: CaptureHandle,
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// The monitor's scale factor: physical pixels per CSS pixel on it.
    pub scale: f64,
}

/// What kind of failure a capture command met.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum CaptureErrorCode {
    /// This system's screen cannot be captured: capture the window from the page instead.
    Unsupported,
    /// The system failed to capture; `ui-capture`'s `capture-failed`.
    CaptureFailed,
    /// No such capture: never made, already taken, expired or pushed out by newer ones.
    Gone,
    /// Asked by a window other than the main one.
    Refused,
}

/// Why a capture command has no picture: a code for the shell, a sentence for the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CaptureError {
    /// What kind of failure.
    pub code: CaptureErrorCode,
    /// In words.
    pub message: String,
}

impl CaptureError {
    fn new(code: CaptureErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<CaptureFailure> for CaptureError {
    fn from(failure: CaptureFailure) -> Self {
        let code = match failure {
            CaptureFailure::Unsupported => CaptureErrorCode::Unsupported,
            CaptureFailure::Failed(_) => CaptureErrorCode::CaptureFailed,
        };
        Self::new(code, failure.to_string())
    }
}

/// The payload of the `global-key` event: which command's key was pressed, and the screen
/// captured at the press. Exactly one of `capture` and `error` is set.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GlobalKeyEvent {
    /// The command, as `global_key_set` named it.
    pub id: String,
    /// The capture, to take with `take_capture`.
    pub capture: Option<CaptureInfo>,
    /// Why there is no capture (`unsupported` on a system whose screen cannot be captured).
    pub error: Option<CaptureError>,
}

fn main_only<R: Runtime>(webview: &Webview<R>) -> Result<(), CaptureError> {
    main_window::main_only(webview.label(), "capture the screen")
        .map_err(|why| CaptureError::new(CaptureErrorCode::Refused, why))
}

/// Captures the monitor under the mouse and holds it; answers its handle and size.
#[tauri::command]
pub async fn capture_screen(
    webview: Webview,
    app: AppHandle,
    captures: State<'_, Captures>,
) -> Result<CaptureInfo, CaptureError> {
    main_only(&webview)?;
    let shot = tauri::async_runtime::spawn_blocking(capture_cursor_monitor)
        .await
        .map_err(|e| {
            CaptureFailure::Failed(format!("The screen capture was interrupted ({e})."))
        })?;
    let info = hold(&captures, shot, Instant::now())?;
    expire_later(app);
    Ok(info)
}

/// The PNG of a held capture, as raw bytes (an `ArrayBuffer` in the page, not JSON), once.
#[tauri::command]
pub async fn take_capture<R: Runtime>(
    webview: Webview<R>,
    captures: State<'_, Captures>,
    handle: CaptureHandle,
) -> Result<Response, CaptureError> {
    main_only(&webview)?;
    captures
        .take(&handle, Instant::now())
        .map(|shot| Response::new(shot.png))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorCode::Gone,
                "The capture is gone: it was taken already or is older than 30 seconds.",
            )
        })
}

/// Registers, replaces or releases (`keys` = null) the system-wide key of command `id`.
/// `taken` when another program holds the key, and always in a dev build, which leaves the
/// keys to the installed Papote ([`registrar`]). Errors are sentences: a binding the system
/// cannot hold, or a failure of the system.
///
/// The global-shortcut plugin registers on the main thread and waits for it, while the keys'
/// lock is held: the work goes to a blocking thread, never an async worker.
#[tauri::command]
pub async fn global_key_set<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    id: String,
    keys: Option<String>,
) -> Result<GlobalKeyAnswer, String> {
    main_window::main_only(webview.label(), "set a system-wide key")?;
    tauri::async_runtime::spawn_blocking(move || {
        let held = app
            .try_state::<GlobalKeys>()
            .ok_or("The system-wide keys are unavailable.")?;
        held.set(registrar(&app).as_ref(), &id, keys.as_deref())
    })
    .await
    .map_err(|e| format!("The system-wide key could not be set ({e})."))?
}

/// The system's keys as this flavour may use them: the global-shortcut plugin in the release, a
/// registrar that takes none in a dev build ([`Flavour::takes_system_keys`]).
fn registrar<R: Runtime>(app: &AppHandle<R>) -> Box<dyn Registrar + '_> {
    if Flavour::current().takes_system_keys() {
        Box::new(PluginRegistrar(app))
    } else {
        Box::new(LeftToTheRelease)
    }
}

/// A new page started loading in the main window (a reload or a navigation): releases every
/// system-wide key, as the new page registers again those it wants, and one held for a command
/// it no longer has would stay taken from every program. Called on the main thread, so the work
/// goes to a blocking thread: a `global_key_set` holding the keys' lock waits on the main
/// thread. The new page's first `global_key_set` comes only once its scripts have loaded and
/// the shell has booted, well after this ran.
pub(crate) fn page_load_started<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(keys) = app.try_state::<GlobalKeys>() else {
            return;
        };
        if let Err(e) = keys.clear(registrar(&app).as_ref()) {
            crate::say(
                &app,
                &format!("releasing the system-wide keys of the old page: {e}"),
            );
        }
    });
}

/// Holds `shot`, if there is one, and describes it.
fn hold(
    captures: &Captures,
    shot: Result<Shot, CaptureFailure>,
    now: Instant,
) -> Result<CaptureInfo, CaptureError> {
    let shot = shot?;
    let (width, height, scale) = (shot.width, shot.height, shot.scale);
    let handle = captures
        .put(shot, now)
        .map_err(|why| CaptureError::new(CaptureErrorCode::CaptureFailed, why))?;
    Ok(CaptureInfo {
        handle,
        width,
        height,
        scale,
    })
}

/// Frees an untaken capture once it expired, rather than at the next capture.
fn expire_later<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(EXPIRY).await;
        if let Some(captures) = app.try_state::<Captures>() {
            captures.drop_expired(Instant::now());
        }
    });
}

/// The global-shortcut plugin as the [`Registrar`] of [`GlobalKeys`].
struct PluginRegistrar<'a, R: Runtime>(&'a AppHandle<R>);

impl<R: Runtime> Registrar for PluginRegistrar<'_, R> {
    fn register(&self, key: Shortcut) -> Result<(), RegisterFailure> {
        self.0
            .global_shortcut()
            .on_shortcut(key, |app, shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    pressed(app, *shortcut);
                }
            })
            .map_err(register_failure)
    }

    fn unregister(&self, key: Shortcut) -> Result<(), String> {
        self.0
            .global_shortcut()
            .unregister(key)
            .map_err(|e| e.to_string())
    }
}

/// Tells "another program holds it" from other failures. The plugin flattens global-hotkey's
/// errors into text: `AlreadyRegistered` (Windows' `ERROR_HOTKEY_ALREADY_REGISTERED`) and
/// `FailedToRegister` (X11 and macOS refusing the grab) both mean the key is held elsewhere.
fn register_failure(error: tauri_plugin_global_shortcut::Error) -> RegisterFailure {
    let text = error.to_string();
    if text.starts_with("HotKey already registered") || text.starts_with("Unable to register") {
        RegisterFailure::Taken
    } else {
        RegisterFailure::Failed(text)
    }
}

/// A system-wide press, heard on the main thread: the work goes to a blocking thread at once,
/// as a capture takes a moment and the keys' lock must not be taken on the main thread (a
/// `global_key_set` holding it waits on that thread).
fn pressed<R: Runtime>(app: &AppHandle<R>, shortcut: Shortcut) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || on_press(&app, &shortcut));
}

/// Capture first, then the window to the front, then the event.
fn on_press<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut) {
    let Some(id) = app
        .try_state::<GlobalKeys>()
        .and_then(|keys| keys.command_of(shortcut))
    else {
        return;
    };
    let shot = capture_cursor_monitor();
    let held = match app.try_state::<Captures>() {
        Some(captures) => hold(&captures, shot, Instant::now()),
        None => Err(CaptureError::new(
            CaptureErrorCode::CaptureFailed,
            "Papote holds no captures yet.",
        )),
    };
    if held.is_ok() {
        expire_later(app.clone());
    }
    bring_to_front(app, "a system-wide key was pressed");
    let (capture, error) = match held {
        Ok(info) => (Some(info), None),
        Err(error) => (None, Some(error)),
    };
    let event = GlobalKeyEvent { id, capture, error };
    if let Err(e) = app.emit_to(MAIN, GLOBAL_KEY_EVENT, event) {
        crate::say(
            app,
            &format!("telling the window of a system-wide key: {e}"),
        );
    }
}

/// Shows, restores and focuses the main window, because `why` (a system-wide key was pressed,
/// Papote was launched again), which the log line says when there is no window. Windows may
/// refuse the focus to a program in the background; the window then waits behind its taskbar
/// button, the veil open in it.
pub(crate) fn bring_to_front<R: Runtime>(app: &AppHandle<R>, why: &str) {
    let Some(window) = app.get_webview_window(MAIN) else {
        crate::say(app, &format!("{why}, but there is no window"));
        return;
    };
    // A minimised window ignores a bare `set_focus`.
    let shown = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(e) = shown {
        crate::say(app, &format!("bringing the window to the front: {e}"));
    }
}

#[cfg(test)]
#[path = "screenshot_commands_tests.rs"]
mod tests;
