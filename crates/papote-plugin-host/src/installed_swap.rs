//! An installed plugin's change put in the catalogue without a restart (wiki: Updates and
//! distribution › Installing from a folder or a zip): after an install, **Undo** or a removal,
//! its entry is replaced by the active version's folder, added, or dropped
//! ([`Host::swap_installed_entry`]). Putting it in force is then a Reload's
//! ([`Host::put_in_force`]): a running process restarted from a dev copy of the new version.
//!
//! The rules are the catalogue's at start ([`crate::catalog::Catalog::load_with`]): a valid
//! local plugin of the id **shadows** the installed one, which then is not loaded, and only the
//! local entry's `shadows` changes; an installed folder whose `plugin.json` names another id
//! or version is refused.

use crate::catalog::{Entry, read_entry};
use crate::host::Host;
use papote_core::plugin::PluginError;
use papote_core::plugin::install::{PluginOrigin, ShadowedInstall};
use papote_core::plugin::install_package::InstalledNow;
use papote_core::plugin::names::PluginId;
use std::sync::Arc;

impl Host {
    /// Puts `now` (the active version of `id` as installed now; `None` once removed) in the
    /// catalogue. `true` when what runs under `id` changed: the caller puts it in force.
    pub(crate) async fn swap_installed_entry(
        &self,
        id: &PluginId,
        now: Option<InstalledNow>,
    ) -> Result<bool, PluginError> {
        let new = match now {
            Some(now) => Some(read_installed(id, now).await?),
            None => None,
        };
        let mut catalog = self
            .inner
            .catalog
            .write()
            .unwrap_or_else(|p| p.into_inner());
        let local = catalog.entries.iter().position(|e| {
            matches!(e.origin, PluginOrigin::Local { .. })
                && matches!(&e.manifest, Ok(m) if m.id == *id)
        });
        if let Some(at) = local {
            let old = &catalog.entries[at];
            let shadows = new.as_ref().and_then(|(_, shadow)| shadow.clone());
            catalog.entries[at] = Arc::new(Entry {
                dir: old.dir.clone(),
                folder: old.folder.clone(),
                manifest: old.manifest.clone(),
                origin: PluginOrigin::Local { shadows },
            });
            drop(catalog);
            self.publish_everywhere(id.as_str());
            return Ok(false);
        }
        let prefix = format!("{id}@");
        let at = catalog.entries.iter().position(|e| {
            matches!(e.origin, PluginOrigin::Installed { .. })
                && match &e.manifest {
                    Ok(m) => m.id == *id,
                    Err(_) => e.folder.starts_with(&prefix),
                }
        });
        let old_key = at.map(|i| catalog.entries[i].key());
        let new_key = new.as_ref().map(|(e, _)| e.key());
        match (at, new) {
            (Some(i), Some((entry, _))) => catalog.entries[i] = Arc::new(entry),
            (None, Some((entry, _))) => catalog.entries.push(Arc::new(entry)),
            (Some(i), None) => {
                catalog.entries.remove(i);
            }
            (None, None) => return Ok(false),
        }
        drop(catalog);
        // A refused folder is keyed `folder:<id>@<version>`, not by the id that is put in force:
        // its key enters or leaves the snapshots here.
        for key in [old_key, new_key].into_iter().flatten() {
            if key != id.as_str() {
                self.publish_everywhere(&key);
            }
        }
        Ok(true)
    }
}

/// The catalogue entry of `now`'s folder, and what a local plugin of the id would say it
/// shadows. Refused, as at start, when its `plugin.json` names another id or version.
async fn read_installed(
    id: &PluginId,
    now: InstalledNow,
) -> Result<(Entry, Option<ShadowedInstall>), PluginError> {
    let dir = now.dir.clone();
    let mut entry = tokio::task::spawn_blocking(move || read_entry(&dir))
        .await
        .map_err(|e| PluginError::Unavailable(e.to_string()))?;
    let record = &now.record;
    entry.folder = format!("{id}@{}", record.active);
    if let Ok(m) = &entry.manifest
        && (m.id != *id || m.version != record.active)
    {
        entry.manifest = Err(format!(
            "installed as {id} {} but its plugin.json says {} {}",
            record.active, m.id, m.version
        ));
    }
    entry.origin = PluginOrigin::installed(record).unwrap_or_default();
    let shadow = record.active_version().map(|v| ShadowedInstall {
        version: record.active.clone(),
        origin: v.origin.clone(),
    });
    Ok((entry, shadow))
}

#[cfg(test)]
#[path = "installed_swap_tests.rs"]
mod tests;
