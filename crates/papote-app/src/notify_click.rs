//! A system notification whose click comes back to the shell: `notify_clickable`.
//!
//! tauri-plugin-notification (2.4.0) hands a desktop notification to the system and never hears
//! of a click on it, so a click did nothing. On Windows this command sends the toast itself,
//! through the same WinRT wrapper the plugin's notify-rust uses (tauri-winrt-notification) and
//! built the same way (same AppUserModelID, same lines, silent: the shell plays its own sound),
//! with an `Activated` handler: a click brings the main window to the front, then sends it
//! [`EVENT`] with the `tag` the shell gave, a [`NotificationClick`]. The shell opens what the
//! tag names.
//!
//! The handler lives in this process: a click is heard while Papote runs, which is when the
//! shell could open anything. Elsewhere than Windows the notification is the plugin's own, and
//! no click is reported: nothing is emitted.

use crate::main_window::main_only;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, Webview};
use ts_rs::TS;

/// The event a click on a notification sends the main window, with a [`NotificationClick`].
pub(crate) const EVENT: &str = "papote://notification-click";

/// What the refusal says the main window alone may do.
const SHOW: &str = "show a notification";

/// The payload of the `papote://notification-click` event: which notification was clicked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NotificationClick {
    /// The `tag` `notify_clickable` was given for it.
    pub tag: String,
}

/// Shows a system notification, `title` over `body`; a click on it brings the main window to
/// the front and sends it [`EVENT`] with `tag` (Windows only: elsewhere a click says nothing).
/// Answers once the system took it, or why it did not.
#[tauri::command]
pub async fn notify_clickable<R: Runtime>(
    webview: Webview<R>,
    title: String,
    body: Option<String>,
    tag: String,
) -> Result<(), String> {
    main_only(webview.label(), SHOW)?;
    let app = webview.app_handle().clone();
    // The system's call blocks: off the async threads, as the plugin's own `notify` is.
    tauri::async_runtime::spawn_blocking(move || show(&app, &title, body.as_deref(), tag))
        .await
        .map_err(|e| failed(&e))?
}

fn failed(why: &dyn std::fmt::Display) -> String {
    format!("The notification could not be shown ({why}).")
}

/// A click: the shell is told first, then the window comes to the front. In that order the
/// shell knows the focus comes from a notification before it sees the focus, so it does not
/// count the conversation shown until then as seen (and mark it read) on the way to the entry.
#[cfg(any(windows, test))]
fn clicked<R: Runtime>(app: &AppHandle<R>, tag: &str) {
    use tauri::Emitter;
    let click = NotificationClick {
        tag: tag.to_owned(),
    };
    if let Err(e) = app.emit_to(crate::MAIN, EVENT, click) {
        crate::say(
            app,
            &format!("telling the window of a notification's click: {e}"),
        );
    }
    crate::screenshot_commands::bring_to_front(app, "a notification was clicked");
}

/// Whether the app runs from cargo's own `target/debug` or `target/release`: there the plugin
/// sends its notifications under PowerShell's AppUserModelID rather than the app's, which no
/// installer registered. The same rule here, so both kinds of notification name the same app.
/// (Papote's builds go to `papote-target`, and a dev build registers its own id: `flavour`.)
#[cfg(any(windows, test))]
fn in_cargo_target(exe_dir: &std::path::Path) -> bool {
    let mut parts = exe_dir.components().rev();
    let profile = parts.next().map(|c| c.as_os_str().to_owned());
    let target = parts.next().map(|c| c.as_os_str().to_owned());
    target.is_some_and(|t| t == "target") && profile.is_some_and(|p| p == "debug" || p == "release")
}

/// The toast as notify-rust builds the plugin's: the title, an empty second line, the body, no
/// sound, the short stay; plus the click.
#[cfg(windows)]
fn show<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    body: Option<&str>,
    tag: String,
) -> Result<(), String> {
    use tauri_winrt_notification::{Duration, Toast};
    let exe = tauri::utils::platform::current_exe().map_err(|e| failed(&e))?;
    let app_id = if exe.parent().is_some_and(in_cargo_target) {
        Toast::POWERSHELL_APP_ID
    } else {
        app.config().identifier.as_str()
    };
    let handle = app.clone();
    Toast::new(app_id)
        .title(title)
        .text1("")
        .text2(body.unwrap_or_default())
        .sound(None)
        .duration(Duration::Short)
        // Any activation: the toast has no buttons, so it is a click on its body.
        .on_activated(move |_action| {
            clicked(&handle, &tag);
            Ok(())
        })
        .show()
        .map_err(|e| failed(&e))
}

/// Elsewhere than Windows: the plugin's own notification. Its desktop side reports no click, so
/// `tag` is unused and [`EVENT`] is never sent.
#[cfg(not(windows))]
fn show<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    body: Option<&str>,
    _tag: String,
) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    let mut note = app.notification().builder().title(title);
    if let Some(body) = body {
        note = note.body(body);
    }
    note.show().map_err(|e| failed(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAIN;
    use crate::mock_ipc::{invoke, window};
    use serde_json::json;
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;
    use tauri::Listener;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    #[test]
    fn only_the_main_window_may_show_a_notification() {
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![notify_clickable])
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let other = window(&app, "popup");
        let args = json!({ "title": "Done", "body": "The build passed.", "tag": "n_1" });
        assert_eq!(
            invoke(&other, "notify_clickable", args),
            Err(json!("Only Papote's main window may show a notification."))
        );
        // The arguments are checked before anything is shown: a tag is required, a body is not.
        let main = window(&app, MAIN);
        assert!(invoke(&main, "notify_clickable", json!({ "title": "Done" })).is_err());
        assert!(
            invoke(
                &other,
                "notify_clickable",
                json!({ "title": "Done", "tag": "n_1" })
            )
            .is_err()
        );
    }

    #[test]
    fn a_click_sends_the_main_window_the_tag() {
        let app = mock_builder()
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let main = window(&app, MAIN);
        let (tx, rx) = mpsc::channel();
        main.listen(EVENT, move |event| {
            let _ = tx.send(event.payload().to_owned());
        });
        clicked(app.handle(), "c_01ABC/m_7");
        let payload = rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|e| panic!("no event: {e}"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&payload).ok(),
            Some(json!({ "tag": "c_01ABC/m_7" }))
        );
    }

    #[test]
    fn a_click_without_a_window_is_only_logged() {
        let app = mock_builder()
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        clicked(app.handle(), "n_1");
    }

    #[test]
    fn only_cargos_own_target_folders_count_as_uninstalled() {
        for dir in ["C:/code/app/target/debug", "/home/me/app/target/release"] {
            assert!(in_cargo_target(Path::new(dir)), "{dir}");
        }
        for dir in [
            "C:/projects/papote-target/debug",
            "C:/projects/papote-target/agent/debug",
            "C:/Users/me/AppData/Local/Papote",
            "C:/code/target/debug/deps",
            "debug",
            "",
        ] {
            assert!(!in_cargo_target(Path::new(dir)), "{dir}");
        }
    }
}
