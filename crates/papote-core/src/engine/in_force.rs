//! The grants of a workspace that may make their plugin act: those whose copy is the one found
//! now ([`crate::plugin::in_force::InForce`]). Every engine reader that loads a plugin's agents,
//! notes, working folder, secrets or asks reads them here; listing the plugins and removing one
//! read the store as it is.

use super::Engine;
use crate::ids::WorkspaceSlug;
use crate::plugin::added::PluginGrant;
use crate::plugin::in_force::InForce;
use crate::store::StoreError;

impl Engine {
    /// The grants of `ws` in force, in the order added: a held-back one (given to another copy
    /// of its plugin) is left out.
    pub(super) async fn added_in_force(
        &self,
        ws: &WorkspaceSlug,
    ) -> Result<Vec<PluginGrant>, StoreError> {
        let added = self.ports.store.added_plugins(ws).await?;
        Ok(self.ports.plugins.in_force(added))
    }
}
