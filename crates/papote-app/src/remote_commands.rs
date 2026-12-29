//! The remote backend setting's commands, for the shell's settings page (main window only):
//! `remote_backend_get`, `remote_backend_set`, `remote_backend_clear` and
//! `remote_backend_restart`. None of them answers the access key: only whether one is saved.
//!
//! A change is saved at once but applies at the next start of the app: the backend the window is
//! connected to, and the connection policy of its page, are fixed when the app starts. The
//! status says `restartRequired`; `remote_backend_restart` stops the sidecar and restarts the app.

use crate::init_scripts::LaunchKey;
use crate::main_window::main_only;
use crate::remote::{FLAG_OFF, Remote, Resolved, Source};
use crate::remote_address::{AccessKey, Address, parse_address};
use crate::remote_csp::Startup;
use crate::remote_keys::OsKeys;
use crate::remote_session::{RemoteError, Sessions};
use crate::supervisor::{Handle, STOP_WAIT};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Runtime, State, Webview};
use zeroize::Zeroizing;

const MANAGE: &str = "change the remote backend";

/// The commands that change where the app connects ask for this start's launch key too, which the
/// page gets only inside the launch seam ([`LaunchKey::init_script`]): page code a plugin runs in
/// the main window has no way to repoint the app.
fn keyed(expected: &LaunchKey, given: &Option<String>) -> Result<(), String> {
    expected.check(given.as_deref())
}

/// The remote backend setting as the app started with it, and the setting itself, in Tauri's
/// state.
pub struct RemoteState {
    /// The saved setting and the environment.
    pub remote: Remote,
    /// What the app planned at its start (the address, no key): what its window is connected to.
    pub running: Resolved,
    /// The session of the backend it is connected to.
    pub sessions: Sessions,
}

impl RemoteState {
    /// The setting `remote`, as the app started with it: `running`.
    pub fn new(remote: Remote, running: Resolved) -> Self {
        Self {
            remote,
            running,
            sessions: Sessions::default(),
        }
    }

    /// The same state trading sessions with `sessions` (a test's server). For tests.
    #[cfg(test)]
    pub fn with_sessions(mut self, sessions: Sessions) -> Self {
        self.sessions = sessions;
        self
    }

    /// The setting kept in `data_dir` (the OS keychain, `PAPOTE_REMOTE_URL` and
    /// `PAPOTE_REMOTE_KEY_FILE` over it), with what was planned before the app was built
    /// ([`Startup`], read once): that plan when it was made for this folder, else a new one. Reads
    /// no key: the keychain is read at the first `launch`. Blocking (files). The second answer
    /// is what the app should say in its log.
    pub fn start(data_dir: &std::path::Path, planned: &Startup) -> (Self, Vec<String>) {
        let remote = Remote::new(
            data_dir,
            Arc::new(OsKeys::for_folder(data_dir)),
            crate::remote::Env::from_process(),
        );
        let mut notes = Vec::new();
        let running = if planned.dir.as_deref() == Some(data_dir) {
            planned.running.clone()
        } else {
            let running = remote.plan();
            if running != planned.running {
                notes.push(
                    "the connection policy was built for another remote backend setting: the \
                     window's connection may be refused"
                        .to_owned(),
                );
            }
            running
        };
        // Behind the experimental `remoteBackend` flag: off, a saved or environment setting is
        // left unused and the app starts its sidecar.
        if remote.set_aside() {
            notes.push(
                "a remote backend is set but the experimental remoteBackend flag is off \
                 (Settings › Experimental): starting the local sidecar"
                    .to_owned(),
            );
        }
        (Self::new(remote, running), notes)
    }

    /// A session for the remote backend at `address` ([`Sessions::session`]); its key is read
    /// from where `source` says, when a trade needs it.
    pub async fn session(
        &self,
        address: &Address,
        source: Source,
        retry: bool,
    ) -> Result<Zeroizing<String>, RemoteError> {
        let (remote, owned) = (self.remote.clone(), address.clone());
        let load = Box::new(move || remote.key_for(&owned, source));
        self.sessions.session(address, load, retry).await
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

/// The status of `state`. Blocking (files and, with the flag on, the keychain). With the flag off
/// it answers from the flag alone: nothing is read from the keychain.
pub fn status(state: &RemoteState) -> RemoteStatus {
    let mut problems = Vec::new();
    let (active, active_address) = match &state.running {
        Resolved::Local => (Active::Local, None),
        Resolved::Remote {
            address,
            source: Source::Saved,
        } => (Active::Saved, Some(address.https())),
        Resolved::Remote {
            address,
            source: Source::Env,
        } => (Active::Env, Some(address.https())),
        Resolved::Broken(why) => {
            problems.push(why.clone());
            (Active::Broken, None)
        }
    };
    if !state.remote.enabled() {
        return RemoteStatus {
            address: None,
            key_set: false,
            active,
            active_address,
            problem: problems.into_iter().next(),
            restart_required: state.running != Resolved::Local,
            enabled: false,
        };
    }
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
    RemoteStatus {
        address,
        key_set,
        active,
        active_address,
        problem: problems.into_iter().next(),
        restart_required: state.remote.plan() != state.running,
        enabled: true,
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

/// Refuses while the experimental flag is off. Blocking (a file).
fn flag_on(state: &RemoteState) -> Result<(), String> {
    if state.remote.enabled() {
        Ok(())
    } else {
        Err(FLAG_OFF.to_owned())
    }
}

/// The saved remote backend setting (never its key). With the flag off, only that it is off.
#[tauri::command]
pub async fn remote_backend_get<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, Arc<RemoteState>>,
) -> Result<RemoteStatus, String> {
    main_only(webview.label(), MANAGE)?;
    let state = state.inner().clone();
    blocking(move || Ok(status(&state))).await
}

/// Saves the remote backend: `address` is `https://host[:port]`, `key` the access key (32 to 128
/// lowercase hex), left out to keep the saved one. The key goes to the OS keychain with its
/// address, the address to the app's settings file. Answers the new status; it applies at the next
/// start. Needs the launch key (`launchKey`) and the experimental flag.
#[tauri::command]
pub async fn remote_backend_set<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, Arc<RemoteState>>,
    expected: State<'_, LaunchKey>,
    launch_key: Option<String>,
    address: String,
    key: Option<String>,
) -> Result<RemoteStatus, String> {
    main_only(webview.label(), MANAGE)?;
    keyed(&expected, &launch_key)?;
    // Both checked before anything is saved; the refusals never hold what was typed.
    let address = parse_address(&address)?;
    let key = key
        .filter(|k| !k.trim().is_empty())
        .map(|k| AccessKey::parse(&k))
        .transpose()?;
    let state = state.inner().clone();
    let shown = state.clone();
    let status = blocking(move || {
        flag_on(&state)?;
        state.remote.save(&address, key.as_ref())?;
        Ok(status(&state))
    })
    .await?;
    // The setting changed: a refused key is tried again, and no session of the old one is kept.
    shown.sessions.forget().await;
    Ok(status)
}

/// Forgets the saved address and key; the app goes back to its own sidecar at the next start
/// (unless `PAPOTE_REMOTE_URL` is set). Works with the flag off: it is the way back. Needs the
/// launch key.
#[tauri::command]
pub async fn remote_backend_clear<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, Arc<RemoteState>>,
    expected: State<'_, LaunchKey>,
    launch_key: Option<String>,
) -> Result<RemoteStatus, String> {
    main_only(webview.label(), MANAGE)?;
    keyed(&expected, &launch_key)?;
    let state = state.inner().clone();
    let shown = state.clone();
    let status = blocking(move || {
        state.remote.clear()?;
        Ok(status(&state))
    })
    .await?;
    shown.sessions.forget().await;
    Ok(status)
}

/// Stops the sidecar (if one runs) and starts the app again, so the saved setting applies.
/// Returns only when it could not. Needs the launch key and the experimental flag.
#[tauri::command]
pub async fn remote_backend_restart<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    state: State<'_, Arc<RemoteState>>,
    expected: State<'_, LaunchKey>,
    launch_key: Option<String>,
    sidecar: State<'_, Handle>,
) -> Result<(), String> {
    main_only(webview.label(), MANAGE)?;
    keyed(&expected, &launch_key)?;
    let state = state.inner().clone();
    blocking(move || flag_on(&state)).await?;
    sidecar.shutdown(STOP_WAIT).await;
    app.restart()
}

#[cfg(test)]
#[path = "remote_commands_tests.rs"]
mod tests;
