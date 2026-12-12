//! The engine's [`FolderSources`] over the [`App`]: `papote.add_plugin_source` adds a local folder
//! source as `plugin.sourceAdd` does, and `papote.reload_plugin_source` reads one again as
//! `plugin.sourceReload` does, over the same code ([`App::save_source`],
//! [`App::reload_folder_source`], [`App::apply_folder`]). The disk reads the core cannot make
//! (a canonical path, a `plugin.json`) are here too.
//!
//! The engine is built before the [`App`] that holds it, so the app is bound once it exists
//! ([`LateFolderSources::bind`]); a call before that, or after the app is gone, is refused.

use crate::methods::App;
use crate::rpc::RpcError;
use crate::sources_methods::blocking;
use async_trait::async_trait;
use papote_core::plugin::folder_sources::{FolderRead, FolderSources, FoundPath, SourceEntry};
use papote_core::plugin::granted_roots::is_network_path;
use papote_core::plugin::sources::{SourceChannel, SourceKind};
use papote_core::plugin::sources_edit::NewSource;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};

/// Most bytes of a `plugin.json` read for the card: a manifest is a few kilobytes.
const MANIFEST_MAX: u64 = 1024 * 1024;

/// The [`FolderSources`] the engine is given before the app exists.
#[derive(Default)]
pub struct LateFolderSources(OnceLock<Weak<App>>);

impl LateFolderSources {
    /// Binds the app; a second call changes nothing.
    pub fn bind(&self, app: &Arc<App>) {
        let _ = self.0.set(Arc::downgrade(app));
    }

    /// The bound app; refused before [`LateFolderSources::bind`] or once it is gone.
    fn app(&self) -> Result<Arc<App>, String> {
        self.0
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| "plugin sources are not available yet".to_owned())
    }
}

/// `path` without the verbatim `\\?\` prefix Windows' canonical form puts before a drive
/// (`\\?\C:\x` is `C:\x`); a verbatim network path (`\\?\UNC\…`) is kept, and stays refused.
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

/// The refusal of a network path, before the disk is touched.
fn network(path: &Path) -> String {
    format!(
        r"{} is a network (UNC) or \\?\ path, which is never read",
        path.display()
    )
}

/// An RPC error as the tool's words.
fn words(e: RpcError) -> String {
    e.message
}

#[async_trait]
impl FolderSources for LateFolderSources {
    async fn canonical(&self, path: &Path) -> Result<Option<FoundPath>, String> {
        if is_network_path(&path.to_string_lossy()) {
            return Err(network(path));
        }
        let path = path.to_path_buf();
        let shown = path.display().to_string();
        tokio::task::spawn_blocking(move || match std::fs::canonicalize(&path) {
            Ok(found) => {
                let is_dir = std::fs::metadata(&found).is_ok_and(|m| m.is_dir());
                Ok(Some(FoundPath {
                    path: plain(found),
                    is_dir,
                }))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{shown} could not be read: {e}")),
        })
        .await
        .map_err(|e| e.to_string())?
    }

    async fn manifest_text(&self, folder: &Path) -> Result<Option<String>, String> {
        if is_network_path(&folder.to_string_lossy()) {
            return Err(network(folder));
        }
        let file = folder.join("plugin.json");
        tokio::task::spawn_blocking(move || {
            let shown = file.display().to_string();
            match std::fs::metadata(&file) {
                Ok(m) if !m.is_file() => return Ok(None),
                Ok(m) if m.len() > MANIFEST_MAX => {
                    return Err(format!(
                        "{shown} is larger than {MANIFEST_MAX} bytes: not a manifest"
                    ));
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(format!("{shown} could not be read: {e}")),
            }
            std::fs::read_to_string(&file)
                .map(Some)
                .map_err(|e| format!("{shown} could not be read: {e}"))
        })
        .await
        .map_err(|e| e.to_string())?
    }

    async fn sources(&self) -> Result<Vec<SourceEntry>, String> {
        self.app()?.folder_source_entries().await.map_err(words)
    }

    async fn add_folder(&self, name: &str, folder: &Path) -> Result<(String, FolderRead), String> {
        self.app()?
            .add_folder_source(name, folder)
            .await
            .map_err(words)
    }

    async fn reload(&self, id: &str) -> Result<FolderRead, String> {
        let (sync, plugins) = self.app()?.reload_folder_source(id).await.map_err(words)?;
        Ok(FolderRead {
            plugins,
            refused: sync.refused,
        })
    }
}

impl App {
    /// Every source for the tools: the saved ones, then the command line's folders, derived.
    async fn folder_source_entries(&self) -> Result<Vec<SourceEntry>, RpcError> {
        let sources = self.plugin_sources()?;
        let store = sources.store.clone();
        let ((), read) = blocking(move || Ok(((), store.read()))).await?;
        let mut entries: Vec<SourceEntry> = read
            .file
            .sources
            .iter()
            .map(|s| SourceEntry {
                id: s.id.to_string(),
                name: s.name.clone(),
                address: s.address.clone(),
                local_folder: s.kind == SourceKind::LocalFolder,
                enabled: s.enabled,
                derived: false,
            })
            .collect();
        let (dirs, reads) = (sources.command_line.clone(), sources.folder_reads.clone());
        let derived = tokio::task::spawn_blocking(move || {
            crate::local_sources::derived_rows(&dirs, &read.file, &reads)
        })
        .await
        .map_err(|e| RpcError::new(crate::rpc::codes::INTERNAL, e.to_string()))?;
        entries.extend(derived.into_iter().map(|r| SourceEntry {
            id: r.id.to_string(),
            name: r.name,
            address: r.address,
            local_folder: r.kind == SourceKind::LocalFolder,
            enabled: r.enabled,
            derived: true,
        }));
        Ok(entries)
    }

    /// Saves the local folder `folder` as the source `name`, as `plugin.sourceAdd` does for a
    /// local folder (no root, no badge, the stable channel), then puts its plugins in the
    /// catalogue. Answers the source's id and what was read.
    async fn add_folder_source(
        &self,
        name: &str,
        folder: &Path,
    ) -> Result<(String, FolderRead), RpcError> {
        let sources = self.plugin_sources()?;
        let address = folder.display().to_string();
        crate::source_add_methods::address_of(SourceKind::LocalFolder, &address).await?;
        let new = NewSource {
            kind: SourceKind::LocalFolder,
            name: name.to_owned(),
            address: address.clone(),
            root_fingerprint: None,
            channel: SourceChannel::default(),
            badge: None,
            confirm_badge: false,
            root_badge: None,
        };
        let (id, _) = self.save_source(&sources, new, None).await?;
        let (sync, plugins) = self.apply_folder(Path::new(&address), true).await?;
        // Its row now says when it was read (`apply_folder` recorded it).
        self.hub.plugin_sources_changed();
        Ok((
            id.to_string(),
            FolderRead {
                plugins,
                refused: sync.refused,
            },
        ))
    }
}

#[cfg(test)]
#[path = "folder_sources_tests.rs"]
mod tests;
