//! `launch`, which hands the shell the sidecar's port and token, and the boot screen's
//! commands: read the status, Retry, Open logs. They answer the main window only. Errors are
//! sentences for the person.

use crate::boot_status::{BootStatus, Tracker};
use crate::init_scripts::LaunchKey;
use crate::log_file::LogFile;
use crate::main_window::main_only;
use crate::remote::Resolved;
use crate::remote_commands::RemoteState;
use crate::supervisor::{Handle, Launch};
use serde::Serialize;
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

/// What `launch` answers: the backend's WebSocket address and the credential for it, the shape
/// `shell/src/api/launch.ts` checks. `Debug` hides the token.
#[derive(Serialize)]
pub struct LaunchAnswer {
    /// `ws://127.0.0.1:<port>` for the sidecar, `wss://host[:port]` for a remote backend.
    url: String,
    /// This start's token (sidecar) or the remote backend's access key.
    token: String,
}

impl std::fmt::Debug for LaunchAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LaunchAnswer")
            .field("url", &self.url)
            .field("token", &"[hidden]")
            .finish()
    }
}

impl LaunchAnswer {
    /// The remote backend of `running`; the sentence of a broken setting; `None` for the sidecar.
    pub(crate) fn remote(running: &Resolved) -> Option<Result<Self, String>> {
        match running {
            Resolved::Local => None,
            Resolved::Broken(why) => Some(Err(why.clone())),
            Resolved::Remote { address, key, .. } => Some(Ok(Self {
                url: address.wss(),
                token: key.expose().to_owned(),
            })),
        }
    }

    fn sidecar(launch: &Launch) -> Self {
        Self {
            url: format!("ws://127.0.0.1:{}", launch.port),
            token: launch.token.expose().to_owned(),
        }
    }
}

/// The backend's address and token, reached by `window.__PAPOTE_LAUNCH__()`, which passes this
/// start's `key` ([`LaunchKey`]): a call without it, or with another, is refused with
/// [`crate::init_scripts::WRONG_KEY`]. A remote backend (the setting the app started with,
/// [`crate::remote`]) answers at once; the sidecar's answer waits while it (re)starts. Fails with
/// a sentence for the person when there is no usable backend.
#[tauri::command]
pub async fn launch<R: Runtime>(
    webview: Webview<R>,
    key: Option<String>,
    launch_key: State<'_, LaunchKey>,
    remote: State<'_, Arc<RemoteState>>,
    sidecar: State<'_, Handle>,
) -> Result<LaunchAnswer, String> {
    main_only(webview.label(), "ask for the backend")?;
    launch_key.check(key.as_deref())?;
    if let Some(answer) = LaunchAnswer::remote(&remote.running) {
        return answer;
    }
    sidecar
        .launch(LAUNCH_WAIT)
        .await
        .map(|l| LaunchAnswer::sidecar(&l))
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
            .manage(Arc::new(RemoteState {
                remote: crate::remote::Remote::new(
                    std::path::Path::new("."),
                    Arc::new(crate::remote::MemoryKeys::default()),
                    crate::remote::Env::default(),
                ),
                running: Resolved::Local,
            }))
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
