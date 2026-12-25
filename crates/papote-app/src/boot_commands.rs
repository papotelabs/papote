//! `launch`, which hands the shell the sidecar's port and token, and the boot screen's
//! commands: read the status, Retry, Open logs. They answer the main window only. Errors are
//! sentences for the person.

use crate::boot_status::{BootStatus, Tracker};
use crate::init_scripts::LaunchKey;
use crate::log_file::LogFile;
use crate::main_window::main_only;
use crate::remote::Resolved;
use crate::remote_address::Address;
use crate::remote_commands::RemoteState;
use crate::remote_session::RemoteError;
use crate::supervisor::{Handle, Launch};
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Runtime, State, Webview};
use tauri_plugin_opener::OpenerExt;
use zeroize::Zeroizing;

/// How long `launch` waits for a starting sidecar before answering with an error (the shell
/// then retries with its own backoff).
const LAUNCH_WAIT: Duration = Duration::from_secs(15);

/// What the boot commands' refusal says the main window alone may do.
const FOLLOW: &str = "follow Papote's start";

/// Where the log file stands: open, or why it could not be.
pub type Logs = Result<LogFile, String>;

/// What `launch` answers: the backend's WebSocket address and the credential for it, the shape
/// `shell/src/api/launch.ts` checks: `{"url": "...", "token": "..."}` for the sidecar, and for a
/// remote backend `{"url": "wss://host[:port]", "token": "<session>", "remote": true}`. `Debug`
/// hides the token, which is zeroed when dropped.
#[derive(Serialize)]
pub struct LaunchAnswer {
    /// `ws://127.0.0.1:<port>` for the sidecar, `wss://host[:port]` for a remote backend.
    url: String,
    /// This start's token (sidecar) or the session traded for the remote backend's access key
    /// (never the key itself).
    #[serde(serialize_with = "secret")]
    token: Zeroizing<String>,
    /// Whether the backend is a remote one; left out for the sidecar.
    #[serde(skip_serializing_if = "is_false")]
    remote: bool,
}

fn secret<S: serde::Serializer>(text: &Zeroizing<String>, out: S) -> Result<S::Ok, S::Error> {
    out.serialize_str(text)
}

fn is_false(flag: &bool) -> bool {
    !flag
}

impl std::fmt::Debug for LaunchAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LaunchAnswer")
            .field("url", &self.url)
            .field("token", &"[hidden]")
            .field("remote", &self.remote)
            .finish()
    }
}

impl LaunchAnswer {
    /// The answer for the remote backend at `address`, with `session` as the credential.
    pub(crate) fn remote(address: &Address, session: Zeroizing<String>) -> Self {
        Self {
            url: address.wss(),
            token: session,
            remote: true,
        }
    }

    fn sidecar(launch: &Launch) -> Self {
        Self {
            url: format!("ws://127.0.0.1:{}", launch.port),
            token: Zeroizing::new(launch.token.expose().to_owned()),
            remote: false,
        }
    }
}

/// What `launch` fails with: a sentence for the sidecar and for a refused call (serialised as a
/// JSON string), or for a remote backend an object `{"kind", "message", "retryAfterS"?}`
/// ([`RemoteError`]) the shell can tell apart.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum LaunchError {
    /// A sentence.
    Sentence(String),
    /// A remote backend's failure.
    Remote(RemoteError),
}

impl From<String> for LaunchError {
    fn from(sentence: String) -> Self {
        Self::Sentence(sentence)
    }
}

impl From<RemoteError> for LaunchError {
    fn from(error: RemoteError) -> Self {
        Self::Remote(error)
    }
}

/// The backend's address and token, reached by `window.__PAPOTE_LAUNCH__()`, which passes this
/// start's `key` ([`LaunchKey`]): a call without it, or with another, is refused with
/// [`crate::init_scripts::WRONG_KEY`]. A remote backend (the setting the app started with,
/// [`crate::remote`]) answers with a session traded for its access key ([`crate::remote_session`]);
/// `retry` asks again after a refused key. The sidecar's answer waits while it (re)starts. Fails
/// with a sentence for the person, or for a remote backend a [`RemoteError`], when there is no
/// usable backend.
#[tauri::command]
pub async fn launch<R: Runtime>(
    webview: Webview<R>,
    key: Option<String>,
    retry: Option<bool>,
    launch_key: State<'_, LaunchKey>,
    remote: State<'_, Arc<RemoteState>>,
    sidecar: State<'_, Handle>,
) -> Result<LaunchAnswer, LaunchError> {
    main_only(webview.label(), "ask for the backend")?;
    launch_key.check(key.as_deref())?;
    match &remote.running {
        Resolved::Local => {}
        Resolved::Broken(why) => return Err(RemoteError::broken(why.clone()).into()),
        Resolved::Remote { address, source } => {
            let session = remote
                .session(address, *source, retry.unwrap_or(false))
                .await?;
            return Ok(LaunchAnswer::remote(address, session));
        }
    }
    Ok(sidecar
        .launch(LAUNCH_WAIT)
        .await
        .map(|l| LaunchAnswer::sidecar(&l))?)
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
            .manage(Arc::new(RemoteState::new(
                crate::remote::Remote::new(
                    std::path::Path::new("."),
                    Arc::new(crate::remote_keys::MemoryKeys::default()),
                    crate::remote::Env::default(),
                ),
                Resolved::Local,
            )))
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

    #[test]
    fn launch_of_an_unusable_remote_setting_says_why_as_an_object_the_shell_can_tell_apart() {
        let tracker = Arc::new(Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None));
        let (handle, _task) = supervise(Arc::new(Never), RestartPolicy::default(), tracker, |_| {});
        let key = LaunchKey::generate().unwrap_or_else(|e| panic!("{e}"));
        let hex = key.expose().to_owned();
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![launch])
            .manage(key)
            .manage(handle)
            .manage(Arc::new(RemoteState::new(
                crate::remote::Remote::new(
                    std::path::Path::new("."),
                    Arc::new(crate::remote_keys::MemoryKeys::default()),
                    crate::remote::Env::default(),
                ),
                Resolved::Broken("The setting is unusable.".into()),
            )))
            .build(mock_context(noop_assets()))
            .unwrap_or_else(|e| panic!("{e}"));
        let main = window(&app, MAIN);
        assert_eq!(
            invoke(&main, "launch", json!({ "key": hex, "retry": true })),
            Err(json!({ "kind": "broken", "message": "The setting is unusable." }))
        );
    }
}
