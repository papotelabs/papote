//! The backend files a grant pins by digest ([`PluginGrant::component_sha256`]): a wasm
//! component, or the files of the plugin a native backend runs. The digest is recorded when the
//! plugin is added, and again by Papote's own changes of the files (an installed update or
//! **Undo**, a **Reload**, a local folder read again: the gateway's `record_new_files`).
//!
//! At each start the files about to run are hashed again ([`check_pin`]):
//!
//! - a plugin read from a **local folder** (the dev loop's `plugins/`, a workspace's
//!   `.papote/plugin`, a saved local folder) is rebuilt in place all the time: a changed file
//!   is logged and it starts;
//! - an **installed** plugin whose files changed any other way does not start under the grant
//!   the person confirmed for the files before: the error says how to accept the change
//!   (Reload it, or update it). So does one whose grant recorded a digest but whose manifest
//!   now names no file of its own to run (`./bin/tool` turned into `sh -c …`).
//!
//! A native backend's digest ([`native_digest`]) covers, in one, every file of the plugin it
//! runs: its program when that is a path in the plugin's folder (`./bin/tool`), and each
//! argument that names a file of the folder (`node backend.mjs` pins `backend.mjs`): the files a
//! dev copy takes as the backend's ([`crate::named_files::backend_files`]). A program found on
//! the `PATH` by its bare name is not the plugin's, and not pinned.

use crate::files::sha256_file;
use crate::host::Slot;
use crate::named_files::backend_files;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::{BackendKind, Manifest};
use sha2::{Digest, Sha256};
use std::path::Path;

/// The digest of `m`'s backend files in `dir`: the SHA-256 of a wasm component; for a native
/// backend, [`native_digest`]. `Ok(None)` without a backend, or for a native one that runs no
/// file of its own. A file that cannot be read is an error. Blocking.
pub(crate) fn backend_digest(dir: &Path, m: &Manifest) -> Result<Option<String>, String> {
    let Some(backend) = &m.backend else {
        return Ok(None);
    };
    match backend.kind() {
        BackendKind::Wasm => {
            let Some(component) = crate::compile::component_of(dir, m) else {
                return Ok(None);
            };
            let digest = sha256_file(&component).map_err(|e| unreadable(&component, &e))?;
            Ok(Some(digest))
        }
        BackendKind::Native => native_digest(dir, m),
    }
}

/// A native backend's digest: the SHA-256 of the list of its files in `dir`, in the order its
/// `run` names them, one `<path>\n<sha256 of the file>\n` each. `Ok(None)` when it runs no file
/// of the plugin's. Blocking.
pub(crate) fn native_digest(dir: &Path, m: &Manifest) -> Result<Option<String>, String> {
    let files = backend_files(dir, m);
    if files.is_empty() {
        return Ok(None);
    }
    let mut list = Sha256::new();
    for (file, _) in files {
        let path = dir.join(file);
        let digest = sha256_file(&path).map_err(|e| unreadable(&path, &e))?;
        list.update(format!("{file}\n{digest}\n").as_bytes());
    }
    Ok(Some(
        list.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    ))
}

fn unreadable(path: &Path, e: &std::io::Error) -> String {
    format!("cannot read its backend file {}: {e}", path.display())
}

/// The error of a start refused because its backend files (`what`) are not those whose
/// digest the grant recorded; `now` is `None` when the manifest names no file to hash.
pub(crate) fn changed_since_recorded(what: &str, recorded: &str, now: Option<&str>) -> String {
    let now = match now {
        Some(now) => format!("sha256 {now} now"),
        None => "none now: its plugin.json names no file of its own to run".to_owned(),
    };
    format!(
        "its {what} changed since its grant recorded them (sha256 {recorded} then, {now}), and \
         not through an update or a Reload, so it does not start under the grant the person \
         confirmed for the files before. To accept the change, Reload it in Settings › Plugins, \
         or update it"
    )
}

/// Whether `slot` may start with the backend files whose digest is `now` under a grant that
/// recorded `recorded`: yes when the grant recorded none (a native grant made before native
/// files were pinned) or the same; otherwise only when `slot` is read from a local folder,
/// with a log line, and refused for an installed plugin ([`changed_since_recorded`]).
pub(crate) fn check_pin(
    slot: &Slot,
    what: &str,
    recorded: Option<&str>,
    now: Option<&str>,
) -> Result<(), String> {
    let Some(recorded) = recorded else {
        return Ok(());
    };
    if now == Some(recorded) {
        return Ok(());
    }
    let (id, ws) = (&slot.manifest.id, &slot.ws);
    let shown = now.unwrap_or("none");
    if slot.local {
        eprintln!(
            "papote-server: plugin {id} in {ws}: its {what} changed since its grant recorded them \
             (sha256 {recorded} then, {shown} now); started: it is read from a local folder"
        );
        return Ok(());
    }
    eprintln!(
        "papote-server: plugin {id} in {ws}: its {what} changed since its grant recorded them \
         (sha256 {recorded} then, {shown} now); not started"
    );
    Err(changed_since_recorded(what, recorded, now))
}

/// [`check_pin`] for a native backend about to run from `dir` (its dev copy, or its folder).
/// Blocking: the files are hashed.
pub(crate) fn check_native(slot: &Slot, dir: &Path, grant: &PluginGrant) -> Result<(), String> {
    let Some(recorded) = grant.component_sha256.as_deref() else {
        return Ok(());
    };
    let now = native_digest(dir, &slot.manifest)?;
    check_pin(slot, "backend files", Some(recorded), now.as_deref())
}

#[cfg(test)]
#[path = "start_pin_tests.rs"]
mod tests;
