//! The digest of a wasm plugin's component, tied to the plan the person confirms: `add_plan`
//! reads it into the plan, and `add` records the digest it reads then, refusing when that is not
//! the one the person confirmed. A child of [`super`].

use super::{
    AddPlan, BackendKind, GatewayError, Manifest, PluginError, PluginGateway, PluginGrant,
};

/// Whether `m` runs a wasm component, the only kind whose digest is recorded.
fn is_wasm(m: &Manifest) -> bool {
    m.backend
        .as_ref()
        .is_some_and(|b| b.kind() == BackendKind::Wasm)
}

impl PluginGateway {
    /// Puts into `shown` (the plan of `plan`, in order) the digest of each wasm component, as
    /// it is now. A component that cannot be read leaves the plan unpinned: the add refuses
    /// then, as it does for any wasm component it cannot read.
    pub(super) async fn pin_components(&self, shown: &mut AddPlan, plan: &[&Manifest]) {
        for (planned, m) in shown.plugins.iter_mut().zip(plan) {
            if is_wasm(m) {
                planned.component_sha256 = self.host.component_digest(m.id.as_str()).await;
            }
        }
    }

    /// Records in `grant` the hash of the wasm component of `m`, its manifest now; nothing for
    /// a native plugin or one without a backend. A wasm component that cannot be read refuses
    /// the add ([`PluginError::Unavailable`]): a wasm grant always records its hash. When the
    /// plan the person confirmed pinned a digest (`pinned`) and the artifact's is another, the
    /// add is refused as [`ChangeRefusal::Changed`](super::ChangeRefusal::Changed).
    pub(super) async fn record_component(
        &self,
        m: &Manifest,
        grant: &mut PluginGrant,
        pinned: Option<&str>,
    ) -> Result<(), GatewayError> {
        grant.component_sha256 = if is_wasm(m) {
            let digest = self.host.component_digest(grant.plugin.as_str()).await;
            let digest = digest.ok_or_else(|| {
                PluginError::Unavailable(format!(
                    "the wasm component of {} cannot be read",
                    grant.plugin
                ))
            })?;
            if pinned.is_some_and(|p| p != digest) {
                let found = self.host.found();
                return Err(super::ChangeRefusal::Changed(super::PluginRef::of(
                    &found,
                    m.id.as_str(),
                ))
                .into());
            }
            Some(digest)
        } else {
            None
        };
        Ok(())
    }
}
