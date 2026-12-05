//! The folders a plugin's file selector may show
//! ([`papote_core::plugin::PluginHost::granted_roots`]): its recorded grant resolved with the
//! same paths its runner is started with ([`Sandbox`]: home, the plugin's own folders, the app
//! data), so the selector offers exactly what the runner would let the plugin reach.

use crate::host::{Host, lock};
use crate::sandbox::Sandbox;
use papote_core::ids::WorkspaceSlug;
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::PluginError;
use papote_core::plugin::granted_roots::{GrantedRoot, granted_roots};
use papote_core::plugin::sandbox::{ResolvedPaths, StartInputs};
use std::path::PathBuf;

impl Host {
    /// The selector's roots of `plugin` in `ws`. Without a [`Sandbox`] the app data folder is
    /// unknown, so no root can be cleared of reaching it: none is offered. A grant that cannot
    /// be resolved here (no workspace folder, a root this OS cannot use, one reaching Papote's
    /// data) offers none either; the plugin could not start with it.
    pub(crate) fn roots_of(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<Vec<GrantedRoot>, PluginError> {
        let grant = {
            let added = lock(&self.inner.added);
            self.inner.grant_in(&added, ws, plugin).cloned()
        };
        let Some(grant) = grant else {
            let reason = if self.inner.entry(plugin).is_some() {
                NotFoundReason::NotAdded
            } else {
                NotFoundReason::UnknownPlugin
            };
            return Err(PluginError::not_found(
                reason,
                format!("plugin {plugin} in workspace {ws}"),
            ));
        };
        let Some(sandbox) = &self.inner.sandbox else {
            return Ok(Vec::new());
        };
        let folder = lock(&self.inner.folders).get(ws).cloned();
        Ok(granted_roots(&grant, &inputs(sandbox, ws, plugin, folder)).unwrap_or_default())
    }
}

/// What the runner of `plugin` in `ws` would be started with, but its component, which the
/// roots do not read.
fn inputs(
    sandbox: &Sandbox,
    ws: &WorkspaceSlug,
    plugin: &str,
    folder: Option<PathBuf>,
) -> StartInputs {
    StartInputs {
        workspace: ws.clone(),
        paths: ResolvedPaths {
            workspace: folder,
            home: sandbox.home.clone(),
            cache: sandbox.cache_dir(ws, plugin),
            data: sandbox.data_dir(ws, plugin),
        },
        component: PathBuf::new(),
        compiled_root: sandbox.compiled_root(),
        app_data: sandbox.app_data.clone(),
    }
}
