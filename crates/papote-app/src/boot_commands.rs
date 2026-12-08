//! `launch`, which hands the shell the sidecar's port and token, and the boot screen's
//! commands: read the status, Retry, Open logs. They answer the main window only. Errors are
//! sentences for the person.

use crate::boot_status::{BootStatus, Tracker};
use crate::init_scripts::LaunchKey;
use crate::log_file::LogFile;
use crate::main_window::main_only;
use crate::supervisor::{Handle, Launch};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Runtime, State, Webview};
use tauri_plugin_opener::OpenerExt;

/// How long `launch` waits for a starting sidecar before answering with an error (the shell
/// then retries with its own backoff).
const LAUNCH_WAIT: Duration = Duration::from_secs(15);

/// What the boot commands' refusal says the main window alone may do.
const FOLLOW: &str = "follow Papote's start";

/// Where the log file stands: open, or why it could not be.
pub type Logs = Result<LogFile, String>;

/// The sidecar's current port and token, reached by `window.__PAPOTE_LAUNCH__()`, which passes
/// this start's `key` ([`LaunchKey`]): a call without it, or with another, is refused with
/// [`crate::init_scripts::WRONG_KEY`]. Waits while it (re)starts; fails with a sentence for the
/// person when it could not be started.
#[tauri::command]
pub async fn launch<R: Runtime>(
    webview: Webview<R>,
    key: Option<String>,
    launch_key: State<'_, LaunchKey>,
    sidecar: State<'_, Handle>,
) -> Result<Launch, String> {
    main_only(webview.label(), "ask for the backend")?;
    launch_key.check(key.as_deref())?;
    sidecar.launch(LAUNCH_WAIT).await
}

/// The boot status now (the page reads it once, then follows the `boot-status` event).
#[tauri::command]
pub async fn boot_status(
    webview: Webview,
    tracker: State<'_, Arc<Tracker>>,
) -> Result<BootStatus, String> {
    main_only(webview.label(), FOLLOW)?;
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
    main_only(webview.label(), FOLLOW)?;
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
    main_only(webview.label(), FOLLOW)?;
    let log = logs.inner().as_ref().map_err(Clone::clone)?;
    let path = log.path().to_string_lossy().into_owned();
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("Papote's log file could not be opened ({e})."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAIN;
    use crate::boot_status::BootFailure;
    use crate::init_scripts::WRONG_KEY;
    use crate::mock_ipc::{invoke, window};
    use crate::policy::RestartPolicy;
    use crate::supervisor::{Running, Starter, supervise};
    use crate::token::LaunchToken;
    use async_trait::async_trait;
    use serde_json::json;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    /// A sidecar that never starts: `launch` must refuse before it waits for one.
    struct Never;

    #[async_trait]
    impl Starter for Never {
        async fn start(
            &self,
            _: &LaunchToken,
            _: &Tracker,
        ) -> Result<(u16, Box<dyn Running>), BootFailure> {
            std::future::pending().await
        }
    }

    #[test]
    fn launch_refuses_a_missing_or_wrong_key() {
        let tracker = Arc::new(Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None));
        // The loop is never run: a call that got past the key would wait for it.
        let (handle, _task) = supervise(Arc::new(Never), RestartPolicy::default(), tracker, |_| {});
        let key = LaunchKey::generate().unwrap_or_else(|e| panic!("{e}"));
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![launch])
            .manage(key)
            .manage(handle)
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let main = window(&app, MAIN);
        for args in [
            json!({}),
            json!({ "key": null }),
            json!({ "key": "" }),
            json!({ "key": "0".repeat(64) }),
        ] {
            assert_eq!(
                invoke(&main, "launch", args.clone()),
                Err(json!(WRONG_KEY)),
                "{args}"
            );
        }
    }
}
