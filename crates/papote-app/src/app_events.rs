//! The app's run events that are logged or acted on: a window's close asked for and its end,
//! the main window moved or resized (remembered for the next start, [`window_keeper`]), the exit
//! asked for, and the exit itself, which stops the sidecar, flushes the log and, under the
//! on-quit policy, installs a downloaded update.

use crate::boot_commands::Logs;
use crate::supervisor::{Handle, STOP_WAIT};
use crate::updater::Updates;
use crate::{LOG_FLUSH, MAIN, say, window_keeper};
#[cfg(windows)]
use crate::{close_source, window_icon};
use tauri::{Manager, RunEvent, WindowEvent};

/// The app's events that are logged or acted on: windows closing, the exit asked for, the exit.
pub(crate) fn on_event(app: &tauri::AppHandle, event: RunEvent, exit_requested: &mut bool) {
    match event {
        RunEvent::WindowEvent { label, event, .. } => on_window_event(app, &label, &event),
        RunEvent::ExitRequested { code, .. } => {
            *exit_requested = true;
            say(app, &exit_requested_line(code));
        }
        RunEvent::Exit => on_exit(app, *exit_requested),
        _ => {}
    }
}

/// The line logged when the exit is asked for, with its code or the reason it has none.
fn exit_requested_line(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("exit requested with code {code}"),
        None => "exit requested without a code (the last window closed)".to_owned(),
    }
}

fn on_window_event(app: &tauri::AppHandle, label: &str, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { .. } => {
            say(
                app,
                &format!("window {label}: close requested{}", close_cause(label)),
            );
            // While the window is still there to be looked at.
            if label == MAIN {
                window_keeper::closing(app);
            }
        }
        // The taskbar button stops flashing once the window is looked at.
        WindowEvent::Focused(true) if label == MAIN => crate::attention::clear(app),
        WindowEvent::Destroyed => say(app, &format!("window {label}: destroyed")),
        // Its size, place and maximised state are remembered for the next start.
        WindowEvent::Moved(_) | WindowEvent::Resized(_) if label == MAIN => {
            window_keeper::changed(app);
        }
        // The icons' sizes follow the DPI (another monitor, another scale).
        #[cfg(windows)]
        WindowEvent::ScaleFactorChanged { .. } => {
            if let Some(window) = app.get_webview_window(label)
                && let Err(e) = window_icon::apply(&window)
            {
                say(app, &format!("window {label}: setting its icons: {e:#}"));
            }
        }
        _ => {}
    }
}

/// The app exits: the sidecar is stopped, the log flushed, and under the on-quit policy a
/// downloaded update installs.
fn on_exit(app: &tauri::AppHandle, exit_requested: bool) {
    if !exit_requested {
        say(app, "exit without request (Windows session ending?)");
    }
    // An exit that asked no window to close (the dev loop's restart) still keeps its state.
    window_keeper::exiting(app);
    let sidecar = app.try_state::<Handle>().map(|s| s.inner().clone());
    if sidecar.is_some() {
        say(app, "stopping papote-server (app exiting)");
    }
    flush_log(app);
    if let Some(sidecar) = sidecar {
        tauri::async_runtime::block_on(sidecar.shutdown(STOP_WAIT));
        flush_log(app);
    }
    // Under the on-quit policy a downloaded update installs now, the sidecar stopped.
    if let Some(updates) = app.try_state::<Updates>() {
        updates.install_on_quit();
    }
}

/// How the close of window `label` arrived, as ` (…)` after `close requested`: on Windows, for the
/// main window, what [`close_source`] saw; elsewhere nothing.
fn close_cause(label: &str) -> String {
    #[cfg(windows)]
    if label == MAIN {
        return format!(" ({})", close_source::take());
    }
    let _ = label;
    String::new()
}

/// Gets the lines said so far into `papote.log` before Windows may end the process.
fn flush_log(app: &tauri::AppHandle) {
    if let Some(Ok(log)) = app.try_state::<Logs>().as_deref() {
        log.flush(LOG_FLUSH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_line_says_its_code_or_why_there_is_none() {
        assert_eq!(exit_requested_line(Some(0)), "exit requested with code 0");
        assert_eq!(exit_requested_line(Some(-1)), "exit requested with code -1");
        assert_eq!(
            exit_requested_line(None),
            "exit requested without a code (the last window closed)"
        );
    }
}
