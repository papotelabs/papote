//! The window's Content Security Policy for the remote backend. `tauri.conf.json` holds the policy
//! of a local backend, with no `wss:`: a policy is fixed when the app is built, before any
//! window, so [`apply`] reads the remote backend setting first and, only when one is set, adds
//! exactly its `wss://host[:port]` to `connect-src`. A change of setting already needs a restart.

use crate::remote::{Env, KeyStore, OsKeys, Remote, Resolved};
use crate::remote_address::Address;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

/// `csp` with `address`'s WebSocket origin added to its `connect-src` (nothing else changes).
pub fn with_remote(csp: &str, address: &Address) -> String {
    csp.split(';')
        .map(str::trim)
        .filter(|directive| !directive.is_empty())
        .map(|directive| {
            if directive == "connect-src" || directive.starts_with("connect-src ") {
                format!("{directive} {}", address.wss())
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
/// the platform's data folder, the release identifier and, in a debug build, `dev`.
pub fn data_dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(var("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(var("HOME")?).join("Library/Application Support")
    } else if let Some(xdg) = var("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(xdg)
    } else {
        PathBuf::from(var("HOME")?).join(".local/share")
    };
    let mut dir = base.join(crate::flavour::RELEASE_IDENTIFIER);
    if cfg!(debug_assertions) {
        dir.push("dev");
    }
    Some(dir)
}

/// Sets the policy of `config` for the backend the app will use, and returns that backend (the
/// setup resolves it again, from the folder Tauri gives it). Blocking (a file and the keychain).
pub fn apply(config: &mut tauri::Config) -> Resolved {
    let Some(dir) = data_dir(|name| std::env::var_os(name)) else {
        return Resolved::Local;
    };
    let keys: Arc<dyn KeyStore> = Arc::new(OsKeys);
    // With the `remoteBackend` flag off the setting is ignored: no `wss:` is added.
    let running = Remote::new(&dir, keys, Env::from_process()).resolve_enabled();
    if let Some(csp) = &config.app.security.csp {
        let csp = for_backend(&csp.to_string(), &running);
        config.app.security.csp = Some(tauri::utils::config::Csp::Policy(csp));
    }
    running
}

#[cfg(test)]
#[path = "remote_csp_tests.rs"]
mod tests;
