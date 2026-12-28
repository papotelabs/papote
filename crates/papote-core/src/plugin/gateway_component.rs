//! The digest of a plugin's backend files ([`PluginGrant::component_sha256`]), tied to what the
//! person confirmed: `add_plan` reads it into the plan, and `add` records the digest it reads
//! then, refusing when that is not the one the person confirmed. Papote's own changes of the
//! files (an installed update or **Undo**, a **Reload**, a local folder read again) record it
//! anew ([`PluginGateway::record_new_files`]), so only a change made some other way keeps an
//! installed plugin from starting. A child of [`super`].

use super::super::names::PluginId;
use super::{
    AddPlan, BackendKind, GatewayError, Manifest, PluginError, PluginGateway, PluginGrant,
};
use crate::ids::WorkspaceSlug;

/// Whether `m` runs a wasm component, whose digest a grant always records.
fn is_wasm(m: &Manifest) -> bool {
    kind_of(m) == Some(BackendKind::Wasm)
}

fn kind_of(m: &Manifest) -> Option<BackendKind> {
    m.backend.as_ref().map(|b| b.kind())
}

impl PluginGateway {
    /// Puts into `shown` (the plan of `plan`, in order) the digest of each plugin's backend
    /// files: a wasm component, or the files of the plugin a native backend runs (none when it
    /// runs only a program found on the `PATH`). A file that cannot be read leaves the plan
    /// unpinned: the add refuses then for a wasm component, as it does for any it cannot read.
    pub(super) async fn pin_components(&self, shown: &mut AddPlan, plan: &[&Manifest]) {
        for (planned, m) in shown.plugins.iter_mut().zip(plan) {
            if kind_of(m).is_some() {
                planned.component_sha256 = self.host.component_digest(m.id.as_str()).await;
            }
        }
    }

    /// The digest of `m`'s backend files as the host reads them now; `None` for a plugin
    /// without a backend, a native one that runs no file of its own, or a file not readable.
    async fn digest_now(&self, m: &Manifest) -> Option<String> {
        match kind_of(m) {
            None => None,
            Some(_) => self.host.component_digest(m.id.as_str()).await,
        }
    }

    /// Records in `grant` the digest of the backend files of `m`, its manifest now: the wasm
    /// component, or the files of the plugin a native backend runs (the host refuses to start
    /// an installed plugin whose files are not the ones recorded here). Nothing for a plugin
    /// without a backend, or a native one that runs only a program found on the `PATH`. A wasm
    /// component that cannot be read refuses the add ([`PluginError::Unavailable`]): a wasm
    /// grant always records its hash. When the plan the person confirmed pinned a digest
    /// (`pinned`) and the artifact's is another, the add is refused as
    /// [`ChangeRefusal::Changed`](super::ChangeRefusal::Changed).
    pub(super) async fn record_component(
        &self,
        m: &Manifest,
        grant: &mut PluginGrant,
        pinned: Option<&str>,
    ) -> Result<(), GatewayError> {
        let digest = self.digest_now(m).await;
        // A wasm grant always records its hash; a native one only when it has a file of the
        // plugin's to pin (the program it runs is not one found on the `PATH`).
        if digest.is_none() && is_wasm(m) {
            return Err(PluginError::Unavailable(format!(
                "the wasm component of {} cannot be read",
                grant.plugin
            ))
            .into());
        }
        if let (Some(pinned), Some(digest)) = (pinned, &digest)
            && pinned != digest
        {
            let found = self.host.found();
            return Err(
                super::ChangeRefusal::Changed(super::PluginRef::of(&found, m.id.as_str())).into(),
            );
        }
        grant.component_sha256 = digest;
        grant.pins_updates = true;
        Ok(())
    }

    /// Papote changed `id`'s files itself (an installed update or **Undo**, a **Reload**, a
    /// local folder read again), its manifest now `m`: records their digest, and `m`'s version
    /// (the version the digest is of), in its grant in every workspace it is added to. No
    /// permission changes. Called before the change is put in force, so the new process starts
    /// under the new digest. Each workspace is held as [`PluginGateway::grant_new`] holds it,
    /// waiting for a change under way. A wasm component that cannot be read now leaves the
    /// grants as they are: its start fails on the file anyway. Every workspace is tried; the
    /// first error is answered after.
    pub(super) async fn record_new_files(
        &self,
        id: &PluginId,
        m: &Manifest,
    ) -> Result<(), GatewayError> {
        let digest = self.digest_now(m).await;
        if digest.is_none() && is_wasm(m) {
            return Ok(());
        }
        let mut failed = None;
        for workspace in self.store.workspaces().await? {
            let slug = &workspace.slug;
            if let Err(e) = self.record_files_in(slug, id, &m.version, &digest).await {
                failed = failed.or(Some(e));
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// [`PluginGateway::record_new_files`] in one workspace, under its hold.
    async fn record_files_in(
        &self,
        workspace: &WorkspaceSlug,
        id: &PluginId,
        version: &str,
        digest: &Option<String>,
    ) -> Result<(), GatewayError> {
        let has = |added: &[PluginGrant]| added.iter().any(|g| g.plugin == *id);
        // Not added here: not held either.
        if !has(&self.store.added_plugins(workspace).await?) {
            return Ok(());
        }
        let _hold = self.hold_waiting(workspace).await?;
        let mut added = self.store.added_plugins(workspace).await?;
        let Some(grant) = added.iter_mut().find(|g| g.plugin == *id) else {
            return Ok(());
        };
        if grant.component_sha256 == *digest && grant.version == version && grant.pins_updates {
            return Ok(());
        }
        grant.component_sha256.clone_from(digest);
        version.clone_into(&mut grant.version);
        grant.pins_updates = true;
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        Ok(())
    }

    /// At load, before anything starts: a grant saved before updates were pinned
    /// ([`PluginGrant::pins_updates`] false) whose version is not its plugin's version now saw
    /// the plugin updated by a Papote that did not record the digest at each update. Its files
    /// as they are are accepted once: their digest and the version are recorded. Every such
    /// grant is then marked as pinning updates, accepted or not, so this happens at most once
    /// per grant: a grant that pins updates is never touched here, and a version bumped in
    /// `plugin.json` with changed files is refused at start like any changed file. A grant of
    /// the plugin's version keeps its digest, so a file changed in place is still refused; so
    /// does one whose wasm component cannot be read now (its start fails on it, and a Reload or
    /// an update records it). `added` (the grants of `workspace`) is saved when it changed.
    pub(super) async fn accept_earlier_updates(
        &self,
        workspace: &WorkspaceSlug,
        added: &mut [PluginGrant],
    ) -> Result<(), GatewayError> {
        let found = self.host.found();
        let mut changed = false;
        for grant in added.iter_mut().filter(|g| !g.pins_updates) {
            grant.pins_updates = true;
            changed = true;
            let Some(m) = found.get(grant.plugin.as_str()) else {
                continue;
            };
            if m.version == grant.version {
                continue;
            }
            let digest = self.digest_now(m).await;
            if digest.is_none() && is_wasm(m) {
                continue;
            }
            grant.component_sha256 = digest;
            grant.version.clone_from(&m.version);
        }
        if changed {
            self.store
                .set_added_plugins(workspace, added.to_vec())
                .await?;
        }
        Ok(())
    }
}
