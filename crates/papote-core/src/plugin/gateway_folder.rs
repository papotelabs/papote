//! The gateway's side of a saved local folder source (wiki: Updates and distribution › Local
//! folders): its plugins put in the catalogue, or taken out, and put in force as a Reload does.

use super::super::local_folder::FolderSync;
use super::super::reload::PluginReload;
use super::{GatewayError, PluginGateway};
use std::path::Path;

impl PluginGateway {
    /// The plugin folders of the local folder `folder` read in place and added to the
    /// catalogue (`present`), those already there read again, or its plugins dropped from it.
    /// Every plugin whose entry changed is put in force in each workspace it is added to, as a
    /// **Reload** does: nothing new is granted, and the digest of its backend files is recorded
    /// in the grants given to this copy ([`PluginGateway::record_new_files`]); a grant given to
    /// another copy of its id (another folder, an installed one) holds it back there. Answers
    /// the sync, and for each plugin that still reads what its manifest asks for beyond the
    /// grant of each workspace ([`PluginGateway::grant_new`] confirms it) and where it is held
    /// back, with why ([`PluginReload::held_back`]). The caller puts back the installed plugins
    /// the sync's `unshadow` names. A store error reading the grants is answered once every
    /// changed plugin is put in force.
    pub async fn local_folder_changed(
        &self,
        folder: &Path,
        present: bool,
    ) -> Result<(FolderSync, Vec<PluginReload>), GatewayError> {
        let sync = self.host.sync_local_folder(folder, present).await?;
        let found = self.host.found();
        let mut reloads = Vec::new();
        let mut failed = None;
        for id in &sync.changed {
            if let Some(manifest) = found.get(id.as_str()).filter(|_| present) {
                if let Err(e) = self.record_new_files(id, manifest).await {
                    failed = failed.or(Some(e));
                }
                match self.reload_answer(id, manifest).await {
                    Ok(reload) => reloads.push(reload),
                    Err(e) => failed = failed.or(Some(e)),
                }
            }
            // Synced already: every plugin is put in force, a store error answered after.
            self.host.reloaded(id);
        }
        match failed {
            Some(e) => Err(e),
            None => Ok((sync, reloads)),
        }
    }
}
