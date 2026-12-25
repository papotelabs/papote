//! The window's Content Security Policy for the remote backend. `tauri.conf.json` holds the policy
//! of a local backend, with no `wss:`: a policy is fixed when the app is built, before any
//! window, so [`apply`] reads the remote backend setting first and, only when one is set, adds
//! exactly its `wss://host[:port]` to `connect-src`. A change of setting already needs a restart.

use crate::remote::{Env, Remote, Resolved};
use crate::remote_address::Address;
use crate::remote_keys::OsKeys;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

/// What the connection policy is built from, read once before the app exists, and handed to the
/// app's state: the data folder it was found in and what it plans there (the address, never a key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    /// The data folder the setting was read in; none when it could not be found.
    pub dir: Option<PathBuf>,
    /// What the app connects to.
    pub running: Resolved,
}

/// The local sidecar's WebSocket source in `connect-src`, which a remote backend has no use for.
const LOCAL_WS: &str = "ws://127.0.0.1:*";

/// `csp` for a remote backend at `address`: its WebSocket origin is added to `connect-src`, which
/// gives up the local sidecar's (nothing connects there). Nothing else changes.
pub fn with_remote(csp: &str, address: &Address) -> String {
    csp.split(';')
        .map(str::trim)
        .filter(|directive| !directive.is_empty())
        .map(|directive| {
            if directive == "connect-src" || directive.starts_with("connect-src ") {
                let kept: Vec<&str> = directive
                    .split_whitespace()
                    .filter(|source| *source != LOCAL_WS)
                    .collect();
                format!("{} {}", kept.join(" "), address.wss())
            } else {
                directive.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The policy for what the app connects to: `csp` as it is for a local backend (or an unusable
/// setting, which connects to nothing), with the remote's origin for a remote one.
pub fn for_backend(csp: &str, running: &Resolved) -> String {
    match running {
        Resolved::Remote { address, .. } => with_remote(csp, address),
        Resolved::Local | Resolved::Broken(_) => csp.to_owned(),
    }
}

/// Where the app keeps its data, as [`crate::main`]'s setup does, but before the app exists:
/// the platform's data folder, the release identifier and, in a debug build, `dev`. A test holds
/// it equal to the folder Tauri gives (`app_data_dir`).
pub fn data_dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(var("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(var("HOME")?).join("Library/Application Support")
    } else if let Some(xdg) = var("XDG_DATA_HOME")
        .map(PathBuf::from)
        // A relative one is ignored, as Tauri (and the XDG rule) ignore it.
        .filter(|dir| dir.is_absolute())
    {
        xdg
    } else {
        PathBuf::from(var("HOME")?).join(".local/share")
    };
    let mut dir = base.join(crate::flavour::RELEASE_IDENTIFIER);
    if cfg!(debug_assertions) {
        dir.push("dev");
    }
    Some(dir)
}

/// Sets the policy of `config` for the backend the app will use, from the address alone (the key
/// is not read here, or anywhere before the first `launch`), and returns what it planned, for the
/// app's state: the setting is read once. Blocking (files).
pub fn apply(config: &mut tauri::Config) -> Startup {
    let Some(dir) = data_dir(|name| std::env::var_os(name)) else {
        return Startup {
            dir: None,
            running: Resolved::Local,
        };
    };
    // With the `remoteBackend` flag off the setting is ignored: no `wss:` is added.
    let remote = Remote::new(
        &dir,
        Arc::new(OsKeys::for_folder(&dir)),
        Env::from_process(),
    );
    let running = remote.plan();
    if let Some(csp) = &config.app.security.csp {
        let csp = for_backend(&csp.to_string(), &running);
        config.app.security.csp = Some(tauri::utils::config::Csp::Policy(csp));
    }
    Startup {
        dir: Some(dir),
        running,
    }
}

#[cfg(test)]
#[path = "remote_csp_tests.rs"]
mod tests;
