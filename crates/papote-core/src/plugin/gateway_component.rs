//! The digest of a wasm plugin's component, tied to the plan the person confirms: `add_plan`
//! reads it into the plan, and `add` records the digest it reads then, refusing when that is not
//! the one the person confirmed. A child of [`super`].

use super::{
    AddPlan, BackendKind, GatewayError, Manifest, PluginError, PluginGateway, PluginGrant,
};

/// Whether `m` runs a wasm component, whose digest a grant always records.
fn is_wasm(m: &Manifest) -> bool {
    kind_of(m) == Some(BackendKind::Wasm)
}

fn kind_of(m: &Manifest) -> Option<BackendKind> {
    m.backend.as_ref().map(|b| b.kind())
}

impl PluginGateway {
    /// Puts into `shown` (the plan of `plan`, in order) the digest of each plugin's backend
    /// file: a wasm component, or a native backend's own program file (a native program found
    /// on the `PATH` has none). A file that cannot be read leaves the plan unpinned: the add
    /// refuses then for a wasm component, as it does for any it cannot read.
    pub(super) async fn pin_components(&self, shown: &mut AddPlan, plan: &[&Manifest]) {
        for (planned, m) in shown.plugins.iter_mut().zip(plan) {
            if kind_of(m).is_some() {
                planned.component_sha256 = self.host.component_digest(m.id.as_str()).await;
            }
        }
    }

    /// Records in `grant` the hash of the backend file of `m`, its manifest now: the wasm
    /// component, or a native backend's own program file (the host refuses to start a plugin
    /// whose file is not the one recorded here). Nothing for a plugin without a backend, or a
    /// native one that runs a program found on the `PATH`. A wasm component that cannot be read
    /// refuses the add ([`PluginError::Unavailable`]): a wasm grant always records its hash,
    /// and so does a native one whose file cannot be read. When the plan the person confirmed
    /// pinned a digest (`pinned`) and the artifact's is another, the add is refused as
    /// [`ChangeRefusal::Changed`](super::ChangeRefusal::Changed).
    pub(super) async fn record_component(
        &self,
        m: &Manifest,
        grant: &mut PluginGrant,
        pinned: Option<&str>,
    ) -> Result<(), GatewayError> {
        let digest = match kind_of(m) {
            None => None,
            Some(_) => self.host.component_digest(grant.plugin.as_str()).await,
        };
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
        Ok(())
    }
}
