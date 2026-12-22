//! The remote backend setting's commands, for the shell's settings page (main window only):
//! `remote_backend_get`, `remote_backend_set`, `remote_backend_clear` and
//! `remote_backend_restart`. None of them answers the access key: only whether one is saved.
//!
//! A change is saved at once but applies at the next start of the app: the backend the window is
//! connected to, and the connection policy of its page, are fixed when the app starts. The
//! status says `restartRequired`; `remote_backend_restart` stops the sidecar and restarts the app.

use crate::main_window::main_only;
use crate::remote::{Remote, Resolved, Source};
use crate::remote_address::{AccessKey, parse_address};
use crate::supervisor::{Handle, STOP_WAIT};
use serde::Serialize;
use tauri::{AppHandle, Runtime, State, Webview};

const MANAGE: &str = "change the remote backend";

/// The remote backend setting as the app started with it, and the setting itself, in Tauri's
/// state.
pub struct RemoteState {
    /// The saved setting and the environment.
    pub remote: Remote,
    /// What the app resolved at its start: what its window is connected to.
    pub running: Resolved,
}

impl RemoteState {
    /// Reads the setting kept in `data_dir` (the OS keychain, `PAPOTE_REMOTE_URL` and
    /// `PAPOTE_REMOTE_KEY_FILE` over it). Blocking.
    pub fn start(data_dir: &std::path::Path) -> Self {
        let remote = Remote::new(
            data_dir,
            std::sync::Arc::new(crate::remote::OsKeys),
            crate::remote::Env::from_process(),
        );
        // Behind the experimental `remoteBackend` flag: off, a saved or environment setting is
        // left unused and the app starts its sidecar.
        if remote.set_aside() {
            let why = "papote-app: a remote backend is set but the experimental remoteBackend \
                       flag is off (Settings › Experimental): starting the local sidecar";
            log::warn!("{why}");
            eprintln!("{why}");
        }
        let running = remote.resolve_enabled();
        Self { remote, running }
    }
}

/// Which backend the window is connected to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Active {
    /// The app's own sidecar.
    Local,
    /// A remote backend from the saved setting.
    Saved,
    /// A remote backend from `PAPOTE_REMOTE_URL`: the saved setting is not used.
    Env,
    /// A remote backend is set but unusable (see `problem`); no backend is running.
    Broken,
}

/// The setting, as the shell reads it. Never holds the access key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    /// The saved address (`https://host[:port]`), none when nothing is saved.
    pub address: Option<String>,
    /// Whether an access key is saved in the OS keychain.
    pub key_set: bool,
    /// Which backend the window is connected to since the app started.
    pub active: Active,
    /// The remote address the window is connected to; none for the sidecar.
    pub active_address: Option<String>,
    /// Why the setting cannot be used, a sentence; none when it can.
    pub problem: Option<String>,
    /// Whether what the next start will connect to (the saved setting or the environment, and
    /// the `remoteBackend` flag, both read now) differs from what the window runs with.
    pub restart_required: bool,
    /// Whether the experimental `remoteBackend` flag is on now, in `experimental.json`. While
    /// off, a saved setting and `PAPOTE_REMOTE_URL` are ignored at start (the sidecar runs).
    pub enabled: bool,
}

/// The status of `state`. Blocking (a file and the keychain).
pub fn status(state: &RemoteState) -> RemoteStatus {
    let mut problems = Vec::new();
    let address = match state.remote.saved_address() {
        Ok(a) => a.map(|a| a.https()),
        Err(why) => {
            problems.push(why);
            None
        }
    };
    let key_set = match state.remote.key_saved() {
        Ok(set) => set,
        Err(why) => {
            problems.push(why);
            false
        }
    };
    let (active, active_address) = match &state.running {
        Resolved::Local => (Active::Local, None),
        Resolved::Remote {
            address,
            source: Source::Saved,
            ..
        } => (Active::Saved, Some(address.https())),
        Resolved::Remote {
            address,
            source: Source::Env,
            ..
        } => (Active::Env, Some(address.https())),
        Resolved::Broken(why) => {
            problems.insert(0, why.clone());
            (Active::Broken, None)
        }
    };
    RemoteStatus {
        address,
        key_set,
        active,
        active_address,
        problem: problems.into_iter().next(),
        restart_required: state.remote.resolve_enabled() != state.running,
        enabled: state.remote.enabled(),
    }
}

/// Runs a blocking step off the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

/// The saved remote backend setting (never its key).
#[tauri::command]
pub async fn remote_backend_get<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, std::sync::Arc<RemoteState>>,
) -> Result<RemoteStatus, String> {
    main_only(webview.label(), MANAGE)?;
    let state = state.inner().clone();
    blocking(move || Ok(status(&state))).await
}

/// Saves the remote backend: `address` is `https://host[:port]`, `key` the access key (32 to 128
/// lowercase hex), left out to keep the saved one. The key goes to the OS keychain, the address
/// to the app's settings file. Answers the new status; it applies at the next start.
#[tauri::command]
pub async fn remote_backend_set<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, std::sync::Arc<RemoteState>>,
    address: String,
    key: Option<String>,
) -> Result<RemoteStatus, String> {
    main_only(webview.label(), MANAGE)?;
    // Both checked before anything is saved; the refusals never hold what was typed.
    let address = parse_address(&address)?;
    let key = key
        .filter(|k| !k.trim().is_empty())
        .map(|k| AccessKey::parse(&k))
        .transpose()?;
    let state = state.inner().clone();
    blocking(move || {
        state.remote.save(&address, key.as_ref())?;
        Ok(status(&state))
    })
    .await
}

/// Forgets the saved address and key; the app goes back to its own sidecar at the next start
/// (unless `PAPOTE_REMOTE_URL` is set).
#[tauri::command]
pub async fn remote_backend_clear<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, std::sync::Arc<RemoteState>>,
) -> Result<RemoteStatus, String> {
    main_only(webview.label(), MANAGE)?;
    let state = state.inner().clone();
    blocking(move || {
        state.remote.clear()?;
        Ok(status(&state))
    })
    .await
}

/// Stops the sidecar (if one runs) and starts the app again, so the saved setting applies.
/// Returns only when it could not.
#[tauri::command]
pub async fn remote_backend_restart<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    sidecar: State<'_, Handle>,
) -> Result<(), String> {
    main_only(webview.label(), MANAGE)?;
    sidecar.shutdown(STOP_WAIT).await;
    app.restart()
}

#[cfg(test)]
#[path = "remote_commands_tests.rs"]
mod tests;
