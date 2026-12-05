//! The boot screen's commands: read the status, Retry, Open logs. Like `launch`, they answer
//! the main window only. Errors are sentences for the person.

use crate::MAIN;
use crate::boot_status::{BootStatus, Tracker};
use crate::log_file::LogFile;
use crate::supervisor::Handle;
use std::sync::Arc;
use tauri::{AppHandle, State, Webview};
use tauri_plugin_opener::OpenerExt;

fn main_only(webview: &Webview) -> Result<(), String> {
    if webview.label() == MAIN {
        Ok(())
    } else {
        Err("Only Papote's main window may follow Papote's start.".into())
    }
}

/// Where the log file stands: open, or why it could not be.
pub type Logs = Result<LogFile, String>;

/// The boot status now (the page reads it once, then follows the `boot-status` event).
#[tauri::command]
pub async fn boot_status(
    webview: Webview,
    tracker: State<'_, Arc<Tracker>>,
) -> Result<BootStatus, String> {
    main_only(&webview)?;
    Ok(tracker.status())
}

/// **Retry**: starts the server again after the app gave up on it, with a fresh restart
/// policy. Does nothing while it is starting or running. Answers the status after asking.
#[tauri::command]
pub async fn boot_retry(
    webview: Webview,
    sidecar: State<'_, Handle>,
    tracker: State<'_, Arc<Tracker>>,
) -> Result<BootStatus, String> {
    main_only(&webview)?;
    sidecar.retry();
    Ok(tracker.status())
}

/// **Open logs**: opens `papote.log` with the system's default program for `.log` files
/// (Notepad on Windows).
#[tauri::command]
pub async fn boot_open_logs(
    webview: Webview,
    app: AppHandle,
    logs: State<'_, Logs>,
) -> Result<(), String> {
    main_only(&webview)?;
    let log = logs.inner().as_ref().map_err(Clone::clone)?;
    let path = log.path().to_string_lossy().into_owned();
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("Papote's log file could not be opened ({e})."))
}
