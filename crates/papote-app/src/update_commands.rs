//! The shell's commands for Papote's own updates (Settings › General). Each answers the whole
//! [`UpdateStatus`] (or the settings), so the shell renders from one value; the same status
//! also arrives as the `update-status` event whenever it changes, download progress included.
//! Errors are sentences for the person. Like `launch`, they answer the main window only.
//!
//! **Behind the `updates` experimental flag** (Settings › Experimental): while it is off, every
//! command here refuses with a sentence saying so ([`Updates::require_enabled`]), the
//! settings ones too.

use crate::main_window::main_only;
use crate::update_settings::UpdateSettings;
use crate::update_state::UpdateStatus;
use crate::updater::Updates;
use tauri::{AppHandle, Runtime, State, Webview};

/// What the update commands' refusal says the main window alone may do.
const MANAGE: &str = "manage Papote's updates";

/// The running version, the channel, the last check and where an update stands.
#[tauri::command]
pub async fn update_status<R: Runtime>(
    webview: Webview<R>,
    updates: State<'_, Updates>,
) -> Result<UpdateStatus, String> {
    main_only(webview.label(), MANAGE)?;
    updates.require_enabled().await?;
    Ok(updates.status())
}

/// Checks the channel's feed now and answers when the check ends. Never installs.
#[tauri::command]
pub async fn update_check<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    updates: State<'_, Updates>,
) -> Result<UpdateStatus, String> {
    main_only(webview.label(), MANAGE)?;
    updates.require_enabled().await?;
    Ok(updates.check(&app).await)
}

/// Starts downloading the update offered; answers at once (`downloading`), progress and the end
/// (`ready` or `error`) come as `update-status` events.
#[tauri::command]
pub async fn update_download<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    updates: State<'_, Updates>,
) -> Result<UpdateStatus, String> {
    main_only(webview.label(), MANAGE)?;
    updates.require_enabled().await?;
    updates.download(&app)
}

/// Cancels a running download; the update stays offered.
#[tauri::command]
pub async fn update_cancel<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    updates: State<'_, Updates>,
) -> Result<UpdateStatus, String> {
    main_only(webview.label(), MANAGE)?;
    updates.require_enabled().await?;
    Ok(updates.cancel(&app))
}

/// Installs the downloaded update and restarts Papote. Answers only if the install could not
/// start (state `error`); refused unless the state is `ready`.
#[tauri::command]
pub async fn update_install<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    updates: State<'_, Updates>,
) -> Result<UpdateStatus, String> {
    main_only(webview.label(), MANAGE)?;
    updates.require_enabled().await?;
    updates.install(&app).await
}

/// The update settings.
#[tauri::command]
pub async fn update_settings_get<R: Runtime>(
    webview: Webview<R>,
    updates: State<'_, Updates>,
) -> Result<UpdateSettings, String> {
    main_only(webview.label(), MANAGE)?;
    updates.require_enabled().await?;
    Ok(updates.settings())
}

/// Saves the update settings and answers them as saved.
#[tauri::command]
pub async fn update_settings_set<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    updates: State<'_, Updates>,
    settings: UpdateSettings,
) -> Result<UpdateSettings, String> {
    main_only(webview.label(), MANAGE)?;
    updates.require_enabled().await?;
    updates.set_settings(&app, settings).await
}
