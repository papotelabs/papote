//! The gateway's side of installing from a folder or a zip (wiki: Updates and distribution ›
//! Installing from a folder or a zip): the plugins found and the store page of a package not
//! installed yet, for the plan the person confirms; and an installed plugin's change (install,
//! **Undo**, removal) put in force without a restart.
//!
//! The package and the installed store are the server's and `papote-plugin-host`'s; this only
//! reaches the host. Adding the plugin to a workspace stays [`PluginGateway::add`]: an install
//! adds it nowhere.

use super::super::added::Found;
use super::super::details::{PluginDetails, details};
use super::super::install_package::InstalledNow;
use super::super::manifest::Manifest;
use super::super::names::PluginId;
use super::super::reload::PluginReload;
use super::{GatewayError, PluginGateway};

impl PluginGateway {
    /// Every plugin found now, valid or refused: what an install plan is checked against.
    pub fn found(&self) -> Found {
        self.host.found()
    }

    /// The store page of a package not installed yet: `m`, its checked manifest, and `agents`,
    /// the names of its agent files, against the plugins found now. Instance-wide, as
    /// [`PluginGateway::details`] without a workspace.
    pub fn package_details(&self, m: &Manifest, agents: Vec<String>) -> PluginDetails {
        let found = self.host.found();
        let valid: Vec<&Manifest> = found.valid.iter().collect();
        details(m, &valid, agents, &self.host.place(None))
    }

    /// `plugin` changed on disk: `now` is its active version as installed now, `None` once it
    /// is removed. The host swaps its catalogue entry; when what runs under the id changed, it
    /// is put in force as a **Reload** puts it (a running process restarted from the new
    /// version, its views published again in every workspace).
    ///
    /// Answers, when the plugin runs from the new version, what its manifest asks for beyond
    /// the grant of each workspace it is added to: confirmed with
    /// [`PluginGateway::grant_new`], as after a Reload. `None` when it was removed, when a
    /// local plugin of its id keeps shadowing it, or when its manifest is refused.
    ///
    /// The digest of the new version's backend files is recorded in each workspace's grant
    /// before it is put in force ([`PluginGateway::record_new_files`]): Papote's own update
    /// starts under the grant, with no permission change. Not for a removal, which an uninstall
    /// makes holding every workspace.
    ///
    /// A store error reading the grants is answered only once the swap is put in force: what
    /// is on disk runs either way.
    pub async fn installed_changed(
        &self,
        plugin: &PluginId,
        now: Option<InstalledNow>,
    ) -> Result<Option<PluginReload>, GatewayError> {
        let removed = now.is_none();
        if !self.host.swap_installed(plugin, now).await? {
            return Ok(None);
        }
        let found = self.host.found();
        let (recorded, answer) = match found.get(plugin.as_str()) {
            Some(manifest) if !removed => {
                let recorded = self.record_new_files(plugin, manifest).await;
                let answer = self
                    .ungranted_everywhere(plugin, manifest)
                    .await
                    .map(|ungranted| PluginReload {
                        plugin: plugin.clone(),
                        version: manifest.version.clone(),
                        ungranted,
                    });
                (recorded, Some(answer))
            }
            _ => (Ok(()), None),
        };
        // Swapped already: put in force before a store error is answered.
        self.host.reloaded(plugin);
        recorded?;
        answer.transpose()
    }
}
