//! Opens the main window as it was left, and keeps `window.json` ([`window_memory`]) in step
//! with it.
//!
//! - At start, [`start`] reads the file and the screens connected now and answers how to open
//!   the window; [`place`] gives that to the window's builder, and [`settle`] makes exact what
//!   the builder got only close.
//! - While Papote runs, each move or resize of the main window is looked at ([`changed`]), and a
//!   change is saved [`SAVE_DELAY`] later: a crash or a kill loses a second of it at most, and
//!   dragging the window writes the file once a second, not at every pixel.
//! - When the window is asked to close ([`closing`]) and when the app exits ([`exiting`]), what
//!   is known is saved at once.
//!
//! On Windows the look is [`crate::window_placement`]'s, which knows the restore rectangle of a
//! maximised or minimised window. Elsewhere it is tauri's: the rectangle is read only while the
//! window is neither maximised nor minimised, and the last one read is kept meanwhile.

use crate::window_memory::{self, Opening, Place, Screen, Seen, WindowMemory};
use crate::{MAIN, say};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow, WebviewWindowBuilder};

/// How long after a change the file is written: long enough that a drag is not a write per
/// pixel, short enough that a kill loses little.
const SAVE_DELAY: Duration = Duration::from_secs(1);

/// What is known of the main window and what the file holds, managed by the app as an
/// `Arc<Keeper>`.
pub(crate) struct Keeper {
    path: PathBuf,
    state: Mutex<State>,
}

struct State {
    /// The window as last seen; what was read from the file until it is first seen.
    latest: Option<WindowMemory>,
    /// What the file holds, as far as this process knows.
    saved: Option<WindowMemory>,
    /// A save is waiting for its delay.
    scheduled: bool,
}

impl Keeper {
    /// A keeper of the file at `path`, which was just read as `read`.
    fn new(path: PathBuf, read: Option<WindowMemory>) -> Self {
        let state = State {
            latest: read,
            saved: read,
            scheduled: false,
        };
        Self {
            path,
            state: Mutex::new(state),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in a look at the window. True when the caller must schedule a save: the window is
    /// not as the file says, and no save is waiting already.
    fn note(&self, seen: Seen) -> bool {
        let mut state = self.state();
        state.latest = Some(WindowMemory::after(state.latest, seen));
        if state.latest == state.saved || state.scheduled {
            return false;
        }
        state.scheduled = true;
        true
    }

    /// Writes the file when the window is not as it says. Blocking. The state stays locked
    /// through the write, so two saves never share the temporary file; a failed one is tried
    /// again by the next change, close or exit.
    fn flush(&self) -> Result<(), String> {
        let mut state = self.state();
        state.scheduled = false;
        let Some(latest) = state.latest else {
            return Ok(());
        };
        if state.saved == Some(latest) {
            return Ok(());
        }
        window_memory::save(&self.path, &latest)?;
        state.saved = Some(latest);
        Ok(())
    }
}

/// Reads how the window was left in `data_dir`, starts keeping it, and answers how to open the
/// window now. A file that cannot be read is said in the log and opens as a first start.
pub(crate) fn start<R: Runtime>(app: &tauri::App<R>, data_dir: &Path) -> Opening {
    let path = window_memory::path_in(data_dir);
    let (memory, warning) = window_memory::load(&path);
    if let Some(why) = warning {
        let text = format!("{why}; the window opens as on a first start");
        say(app.handle(), &text);
    }
    app.manage(Arc::new(Keeper::new(path, memory)));
    // Without the screens, a remembered place cannot be told from one on a screen now gone: the
    // window is then centred.
    let screens: Vec<Screen> = app
        .available_monitors()
        .map(|all| all.iter().map(screen).collect())
        .unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten().as_ref().map(screen);
    window_memory::opening(memory, &screens, primary)
}

/// A monitor's work area and scale.
fn screen(monitor: &tauri::Monitor) -> Screen {
    let area = monitor.work_area();
    Screen {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width,
        height: area.size.height,
        scale: monitor.scale_factor(),
    }
}

/// Gives the window's builder its size, its place and whether it opens maximised. Maximised,
/// the size and place are those the window goes back to when un-maximised.
pub(crate) fn place<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
    opening: &Opening,
) -> WebviewWindowBuilder<'a, R, M> {
    let builder = builder
        .inner_size(opening.width, opening.height)
        .maximized(opening.maximized);
    match opening.place {
        Place::System => builder,
        Place::Centered => builder.center(),
        Place::At {
            logical: (x, y), ..
        } => builder.position(x, y),
    }
}

/// Gives the window, just built, the exact rectangle it is to open at (or restore to, when
/// maximised) where the builder was only close. Windows only, where it is known to be:
/// [`crate::window_placement`] says how. Called on the main thread.
pub(crate) fn settle<R: Runtime>(window: &WebviewWindow<R>, opening: &Opening) {
    #[cfg(windows)]
    if let Place::At { exact, .. } = opening.place
        && let Ok(hwnd) = window.hwnd()
    {
        // tauri's HWND comes from another `windows` version: pass the raw handle across.
        crate::window_placement::settle(windows::Win32::Foundation::HWND(hwnd.0), exact);
    }
    #[cfg(not(windows))]
    let _ = (window, opening);
}

/// The main window moved or changed size (maximising and minimising do both): looks at it and,
/// when it is not as the file says, saves [`SAVE_DELAY`] later. Called on the main thread.
pub(crate) fn changed<R: Runtime>(app: &AppHandle<R>) {
    let Some(keeper) = app.try_state::<Arc<Keeper>>() else {
        return;
    };
    if !look(app, &keeper) {
        return;
    }
    let (app, keeper) = (app.clone(), keeper.inner().clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SAVE_DELAY).await;
        // A file write: off the async threads.
        let _ = tauri::async_runtime::spawn_blocking(move || save(&app, &keeper)).await;
    });
}

/// The main window is asked to close: looks at it a last time and saves at once. Called on the
/// main thread.
pub(crate) fn closing<R: Runtime>(app: &AppHandle<R>) {
    if let Some(keeper) = app.try_state::<Arc<Keeper>>() {
        look(app, &keeper);
        save(app, &keeper);
    }
}

/// The app exits (with or without its window having been asked to close): saves what is known.
pub(crate) fn exiting<R: Runtime>(app: &AppHandle<R>) {
    if let Some(keeper) = app.try_state::<Arc<Keeper>>() {
        save(app, &keeper);
    }
}

/// Looks at the main window, if it is there and can be read. True when a save must be scheduled.
fn look<R: Runtime>(app: &AppHandle<R>, keeper: &Keeper) -> bool {
    app.get_webview_window(MAIN)
        .and_then(|window| see(&window))
        .is_some_and(|seen| keeper.note(seen))
}

fn save<R: Runtime>(app: &AppHandle<R>, keeper: &Keeper) {
    if let Err(why) = keeper.flush() {
        say(app, &format!("the window's size and place: {why}"));
    }
}

/// What the window looks like now; none when it cannot be told, or in full screen (which is
/// neither a size to remember nor maximised).
fn see<R: Runtime>(window: &WebviewWindow<R>) -> Option<Seen> {
    if window.is_fullscreen().ok()? {
        return None;
    }
    see_placed(window)
}

#[cfg(windows)]
fn see_placed<R: Runtime>(window: &WebviewWindow<R>) -> Option<Seen> {
    // tauri's HWND comes from another `windows` version: pass the raw handle across.
    let hwnd = windows::Win32::Foundation::HWND(window.hwnd().ok()?.0);
    crate::window_placement::seen(hwnd)
}

#[cfg(not(windows))]
fn see_placed<R: Runtime>(window: &WebviewWindow<R>) -> Option<Seen> {
    // Minimised, nothing can be told: what was seen before stands.
    if window.is_minimized().ok()? {
        return None;
    }
    let maximized = window.is_maximized().ok()?;
    let normal = if maximized {
        None
    } else {
        let at = window.outer_position().ok()?;
        let size = window.inner_size().ok()?;
        window_memory::NormalRect::new(at.x, at.y, size.width, size.height)
    };
    Some(Seen { maximized, normal })
}

#[cfg(test)]
#[path = "window_keeper_tests.rs"]
mod tests;
