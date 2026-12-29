//! The taskbar button's call for attention: `request_attention` flashes it while the main window
//! is not focused, and it stops when the window gets focus ([`clear`]).

use crate::main_window::main_only;
use crate::{MAIN, say};
use tauri::{AppHandle, Manager, Runtime, UserAttentionType, Webview};

/// What the command does, for the refusal of another window.
const WHAT: &str = "ask for the person's attention";

/// Makes the main window's taskbar button flash until the window comes to the front, unless the
/// window is focused already (then it does nothing). Answers `Ok` either way; a failure of the
/// system is logged only.
#[tauri::command]
pub fn request_attention<R: Runtime>(webview: Webview<R>) -> Result<(), String> {
    main_only(webview.label(), WHAT)?;
    let app = webview.app_handle();
    if let Some(window) = app.get_webview_window(MAIN) {
        // A window whose focus cannot be read is taken as not focused.
        if !window.is_focused().unwrap_or(false)
            && let Err(e) = window.request_user_attention(Some(UserAttentionType::Critical))
        {
            say(app, &format!("requesting attention: {e}"));
        }
    }
    Ok(())
}

/// Takes the call for attention off the main window (it got focus).
pub(crate) fn clear<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN)
        && let Err(e) = window.request_user_attention(None)
    {
        say(app, &format!("clearing the request for attention: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_ipc::{invoke, window};
    use serde_json::json;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    fn app() -> tauri::App<tauri::test::MockRuntime> {
        mock_builder()
            .invoke_handler(tauri::generate_handler![request_attention])
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn only_the_main_window_may_ask_for_attention() {
        let app = app();
        let other = window(&app, "popup");
        assert_eq!(
            invoke(&other, "request_attention", json!({})),
            Err(json!(
                "Only Papote's main window may ask for the person's attention."
            ))
        );
    }

    #[test]
    fn the_main_window_is_answered_ok() {
        let app = app();
        let main = window(&app, MAIN);
        assert_eq!(
            invoke(&main, "request_attention", json!({})),
            Ok(json!(null))
        );
        clear(app.handle());
    }
}
