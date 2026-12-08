//! The built-in source (wiki: Updates and distribution › What ships inside the app): the offline
//! export of the release's plugins, carried by the installer as the Tauri resource
//! `builtin-plugins/` beside the executables, registered as a saved `offline-export` source.
//!
//! - **Registered at start** of an installed (non-debug) app by [`register`]: id [`BUILT_IN_ID`],
//!   named [`BUILT_IN_NAME`], its root (the export's `metadata/1.root.json`, shipped inside the
//!   signed installer, so as trusted as the app itself) kept in `plugin-sources/built-in/`.
//!   Registering twice changes nothing.
//! - **Follows the installation:** a moved or updated app finds the folder elsewhere, so the saved
//!   address is rewritten; a new root (the release changed its key) replaces the old one and
//!   drops the old trust state. The person's choices (turned off, moved, its channel) are kept.
//! - **Ordinary:** its plugins are installable, removable and updated like any other source's: a
//!   newer version in the Papote catalogue wins by version, signature permitting. It is read from
//!   a folder, so it works while `remoteMarketplace` is off ([`crate::source_gate`]); the
//!   start-up check of it is [`crate::methods::App::start_source_checks`].
//! - **Not removable by design of the file, so re-created:** a source the person removes is
//!   registered again at the next start (turn it off to hide it).
//! - **Adds no plugin to any workspace:** it only offers; the person (or an agent, through
//!   `papote.propose_plugin`) adds what is wanted.

use crate::boot_out::BootOut;
use crate::source_checks::same_fingerprint;
use papote_artifacts::client::root_fingerprint;
use papote_core::plugin::sources::{SavedSource, SourceChannel, SourceId, SourceKind, SourcesFile};
use papote_plugin_host::sources::{ROOT_FILE, SourcesStore};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The source's id, fixed. (`builtin` is reserved: no saved source may have it.)
pub const BUILT_IN_ID: &str = "built-in";
/// The source's name, as the Marketplace shows it.
pub const BUILT_IN_NAME: &str = "Papote (built in)";
/// The folder of the export, the Tauri resource's destination, beside the executables.
pub const BUNDLE_FOLDER: &str = "builtin-plugins";
/// The export's first root, which the source trusts (a TUF repository's anchor).
const FIRST_ROOT: &str = "1.root.json";

/// What [`register`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registered {
    /// There is no export beside the app (a development build, a portable copy): nothing saved.
    NoBundle,
    /// The source was not saved: it is now.
    Created,
    /// The source was saved with another address or root: brought up to date.
    Updated,
    /// The source was already as it should be.
    Unchanged,
}

/// Where the export is for the executable `exe`: [`BUNDLE_FOLDER`] beside it.
pub fn bundle_beside(exe: &Path) -> Option<PathBuf> {
    Some(exe.parent()?.join(BUNDLE_FOLDER))
}

/// At the server's start: in an installed (non-debug) app, [`register`]s the export beside this
/// executable and says what happened on the boot screen and the log. A debug build does nothing
/// (it reads the repository's `plugins/` as local plugins). A failure is said and never stops
/// the start: the Marketplace just lacks the source.
pub async fn register_at_start(store: &Arc<SourcesStore>, boot: &BootOut) {
    if cfg!(debug_assertions) {
        return;
    }
    let Some(bundle) = std::env::current_exe()
        .ok()
        .and_then(|exe| bundle_beside(&exe))
    else {
        return;
    };
    let store = store.clone();
    let said = match tokio::task::spawn_blocking(move || register(&store, &bundle)).await {
        Ok(Ok(Registered::NoBundle)) => "built-in plugins: none beside this app".to_owned(),
        Ok(Ok(done)) => format!("built-in plugins: source {done:?}"),
        Ok(Err(why)) => format!("built-in plugins: source not registered ({why})"),
        Err(e) => format!("built-in plugins: source not registered ({e})"),
    };
    boot.log(&said);
    eprintln!("papote-server: {said}");
}

/// Saves the built-in source over the export in `bundle` when the sources do not have it as it
/// should be (see the module), keeping its root as `plugin-sources/built-in/root.json`.
/// `bundle` with no `metadata/1.root.json` is [`Registered::NoBundle`], not a failure. Fails,
/// changing nothing saved, with why when the root cannot be read, the id is taken by another kind
/// of source, or the result would break the file's rules. Blocking.
pub fn register(store: &SourcesStore, bundle: &Path) -> Result<Registered, String> {
    let root_path = bundle.join("metadata").join(FIRST_ROOT);
    let root = match std::fs::read(&root_path) {
        Ok(root) => root,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Registered::NoBundle),
        Err(e) => return Err(format!("{}: {e}", root_path.display())),
    };
    let shown = |e: String| format!("{}: {e}", root_path.display());
    let fingerprint = root_fingerprint(&root).map_err(shown)?;
    let address = std::path::absolute(bundle)
        .map_err(|e| format!("{}: {e}", bundle.display()))?
        .to_string_lossy()
        .into_owned();
    let id = SourceId::parse(BUILT_IN_ID).map_err(|e| e.to_string())?;
    let state_dir = store.state_dir(&id);
    let root_kept = std::fs::read(state_dir.join(ROOT_FILE)).is_ok_and(|kept| kept == root);

    let mut file = store.read().file;
    let (done, new_root) = match file.sources.iter().find(|s| s.id == id) {
        Some(s) if s.kind != SourceKind::OfflineExport => {
            return Err(format!("the source {id} is not an offline export"));
        }
        Some(s) => {
            let same_root = s
                .root_fingerprint
                .as_deref()
                .is_some_and(|f| same_fingerprint(f, &fingerprint));
            if same_root && root_kept && s.address.as_deref() == Some(address.as_str()) {
                return Ok(Registered::Unchanged);
            }
            (Registered::Updated, !same_root)
        }
        None => (Registered::Created, true),
    };
    let change = Change {
        address,
        fingerprint,
        new_root,
    };
    // Tried on the copy read first, so a result that breaks the file's rules changes nothing.
    change.apply(&mut file, &id);
    file.check()?;
    if new_root {
        remove_state(&state_dir)?;
    }
    if new_root || !root_kept {
        keep_root(&state_dir, &root)?;
    }
    // The edit made again to the file as it is under the store's lock, not the copy put back.
    if let Err(e) = store.change(|f| {
        change.apply(f, &id);
        Ok(())
    }) {
        if new_root {
            // As `SourcesStore::add`: no new root is left for a record that was not saved; the
            // next start writes both again.
            let _ = remove_state(&state_dir);
        }
        return Err(e.to_string());
    }
    Ok(done)
}

/// What [`register`] sets on the built-in source's record.
struct Change {
    address: String,
    fingerprint: String,
    /// The root is another: what was learnt of the old root's repository is forgotten.
    new_root: bool,
}

impl Change {
    /// Sets the record `id` in `file`, adding it when it is not there.
    fn apply(&self, file: &mut SourcesFile, id: &SourceId) {
        let Some(s) = file.sources.iter_mut().find(|s| s.id == *id) else {
            let new = new_source(id.clone(), self.address.clone(), self.fingerprint.clone());
            file.sources.push(new);
            return;
        };
        s.address = Some(self.address.clone());
        s.root_fingerprint = Some(self.fingerprint.clone());
        if self.new_root {
            s.last_checked = None;
            s.unreachable_since = None;
            s.problem = None;
        }
    }
}

/// The source as first saved: on, stable, never checked, no badge of its own (its root gives
/// "Papote" when it is the catalogue's).
fn new_source(id: SourceId, address: String, fingerprint: String) -> SavedSource {
    SavedSource {
        id,
        kind: SourceKind::OfflineExport,
        name: BUILT_IN_NAME.to_owned(),
        address: Some(address),
        root_fingerprint: Some(fingerprint),
        channel: SourceChannel::Stable,
        enabled: true,
        badge: None,
        last_checked: None,
        unreachable_since: None,
        problem: None,
    }
}

/// Removes the trust state folder; one that is not there is no failure.
fn remove_state(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}

/// Writes `root` as `<dir>/root.json`, whole ([`crate::atomic_file`]), the folder made if need
/// be.
fn keep_root(dir: &Path, root: &[u8]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(ROOT_FILE);
    crate::atomic_file::write(&path, root).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_is_beside_the_executable() {
        let exe = Path::new("app").join("papote-server.exe");
        assert_eq!(
            bundle_beside(&exe),
            Some(Path::new("app").join(BUNDLE_FOLDER))
        );
    }

    #[test]
    fn the_id_and_name_are_valid_and_fit_the_files_rules() {
        let id = SourceId::parse(BUILT_IN_ID).unwrap();
        assert!(
            !id.is_reserved(),
            "a saved source may not have a reserved id"
        );
        assert!(!papote_core::plugin::sources::is_reserved_label(
            BUILT_IN_NAME
        ));
    }

    #[test]
    fn no_export_beside_the_app_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourcesStore::new(dir.path());
        let done = register(&store, &dir.path().join(BUNDLE_FOLDER)).unwrap();
        assert_eq!(done, Registered::NoBundle);
        assert!(!store.path().exists());
    }
}
