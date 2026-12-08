//! A saved **local folder** source put in the catalogue, or taken out, without a restart (wiki:
//! Updates and distribution › Local folders): [`Host::sync_folder_entries`].
//!
//! The rules are the catalogue's at start ([`crate::catalog::Catalog::load_with`]): a folder
//! holds one plugin (its own `plugin.json`) or several (`<folder>/<plugin>/plugin.json`); the
//! first valid entry of an id keeps it; a valid local plugin **shadows** the installed one of its
//! id, which is then not in the catalogue. Taking the folder out drops its entries; an installed
//! plugin one of them shadowed is put back by the caller ([`FolderSync::unshadow`]).

use crate::catalog::{Entry, list_folders, read_entry, same_path};
use crate::host::Host;
use papote_core::plugin::PluginError;
use papote_core::plugin::install::{PluginOrigin, ShadowedInstall};
use papote_core::plugin::local_folder::FolderSync;
use std::path::Path;
use std::sync::Arc;

impl Host {
    /// With `present`, adds the plugin folders of `folder` that are not in the catalogue yet
    /// and reads again (a Reload's first half) those already there; without, drops the local
    /// entries read from it. Returns what to put in force, what to put back, and the folders
    /// refused.
    pub(crate) async fn sync_folder_entries(
        &self,
        folder: &Path,
        present: bool,
    ) -> Result<FolderSync, PluginError> {
        let folder = std::path::absolute(folder)
            .map_err(|e| PluginError::Invalid(format!("{}: {e}", folder.display())))?;
        let (entries, mut sync) = match present {
            true => {
                let at = folder.clone();
                tokio::task::spawn_blocking(move || read_folder(&at))
                    .await
                    .map_err(|e| PluginError::Unavailable(e.to_string()))?
            }
            false => (Vec::new(), FolderSync::default()),
        };
        let mut keys = Vec::new();
        let mut there = Vec::new();
        {
            let mut catalog = self
                .inner
                .catalog
                .write()
                .unwrap_or_else(|p| p.into_inner());
            if present {
                for entry in entries {
                    let added =
                        add_entry(&mut catalog.entries, entry, &folder, &mut sync, &mut keys);
                    there.extend(added);
                }
            } else {
                drop_entries(&mut catalog.entries, &folder, &mut sync, &mut keys);
            }
        }
        // A refused folder is keyed `folder:<name>`, not by an id put in force.
        for key in keys {
            self.publish_everywhere(&key);
        }
        // What was there is a Reload: read again, and put in force by the caller.
        for key in there {
            match self.reread_entry(&key).await {
                Ok(id) => sync.changed.push(id),
                Err(e) => sync.refused.push(format!("{key}: {e}")),
            }
        }
        Ok(sync)
    }
}

#[cfg(test)]
#[path = "local_folders_tests.rs"]
mod tests;

/// The entries of `folder`'s plugin folders as they read now, and the problems listing it had.
fn read_folder(folder: &Path) -> (Vec<Entry>, FolderSync) {
    let mut warnings = Vec::new();
    let dirs = list_folders(std::slice::from_ref(&folder.to_owned()), &mut warnings);
    let sync = FolderSync {
        refused: warnings,
        ..FolderSync::default()
    };
    let entries = dirs
        .iter()
        .map(|(_, dir)| Entry {
            sources: vec![folder.to_owned()],
            ..read_entry(dir)
        })
        .collect();
    (entries, sync)
}

/// Adds `entry` (listed by the saved folder `source`) unless its folder is already there,
/// when the key of the local entry that is returned (to read again), `source` now among those
/// that keep it; a valid id another local entry has is refused, one an installed entry has is
/// hidden by it.
fn add_entry(
    entries: &mut Vec<Arc<Entry>>,
    mut entry: Entry,
    source: &Path,
    sync: &mut FolderSync,
    keys: &mut Vec<String>,
) -> Option<String> {
    if let Some(there) = entries.iter_mut().find(|e| same_path(&e.dir, &entry.dir)) {
        if !matches!(there.origin, PluginOrigin::Local { .. }) {
            return None;
        }
        if !there.sources.iter().any(|s| same_path(s, source)) {
            let mut kept = Entry::clone(there);
            kept.sources.push(source.to_owned());
            *there = Arc::new(kept);
        }
        return Some(there.key());
    }
    let mut shadowed = None;
    if let Ok(m) = &entry.manifest {
        let local = |e: &Arc<Entry>| matches!(e.origin, PluginOrigin::Local { .. });
        let same = |e: &Arc<Entry>| matches!(&e.manifest, Ok(o) if o.id == m.id);
        if let Some(first) = entries.iter().find(|e| local(e) && same(e)) {
            let why = format!(
                "id {:?} is already used by {}",
                m.id.as_str(),
                first.dir.display()
            );
            entry.manifest = Err(why);
        } else if let Some(at) = entries.iter().position(|e| !local(e) && same(e)) {
            let installed = entries.remove(at);
            if let PluginOrigin::Installed { origin, .. } = &installed.origin {
                shadowed = Some(ShadowedInstall {
                    version: m_version(&installed),
                    origin: origin.clone(),
                });
            }
        }
    }
    match &entry.manifest {
        Ok(m) => sync.changed.push(m.id.clone()),
        Err(why) => {
            sync.refused.push(format!("{}: {why}", entry.dir.display()));
            keys.push(entry.key());
        }
    }
    entry.origin = PluginOrigin::Local { shadows: shadowed };
    entries.push(Arc::new(entry));
    None
}

/// The version of the installed entry `e`, as its manifest says.
fn m_version(e: &Entry) -> String {
    e.manifest
        .as_ref()
        .map(|m| m.version.clone())
        .unwrap_or_default()
}

/// Drops the local entries read from `folder` (its own manifest, or its plugin folders) that
/// no other saved folder still lists; those another one lists stay, without `folder`.
fn drop_entries(
    entries: &mut Vec<Arc<Entry>>,
    folder: &Path,
    sync: &mut FolderSync,
    keys: &mut Vec<String>,
) {
    for e in entries.iter_mut() {
        let listed = e.sources.iter().any(|s| same_path(s, folder));
        if listed && e.sources.len() > 1 {
            let mut kept = Entry::clone(e);
            kept.sources.retain(|s| !same_path(s, folder));
            *e = Arc::new(kept);
        }
    }
    entries.retain(|e| {
        let PluginOrigin::Local { shadows } = &e.origin else {
            return true;
        };
        if !matches!(e.sources.as_slice(), [only] if same_path(only, folder)) {
            return true;
        }
        match &e.manifest {
            Ok(m) => {
                sync.changed.push(m.id.clone());
                if shadows.is_some() {
                    sync.unshadow.push(m.id.clone());
                }
            }
            Err(_) => keys.push(e.key()),
        }
        false
    });
}
