//! The gateway's side of a plugin's programs: finding them, reading their versions and recording
//! the result in the grant, when a plugin is added and by **Detect again**
//! ([`super::super::program_check`]; wiki: Plugin sandbox › Grants and recorded paths).

use super::super::added::PluginGrant;
use super::super::permissions::{ProgramRequirement, parse_program};
use super::super::program_check::{ProgramCheck, judge, recorded_paths};
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::plugin::PluginError;

impl PluginGateway {
    /// **Detect again**: finds the plugin's granted programs on the `PATH` anew, reads their
    /// versions, and replaces what its grant in `workspace` records of them
    /// ([`PluginGrant::program_checks`], and the usable ones' paths); nothing else of the grant
    /// changes. Returns the grant as recorded now. A running wasm plugin's runner gets the new
    /// paths at once (the host sends it the grant as it is now), so it need not be restarted.
    pub async fn detect_programs(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<PluginGrant, GatewayError> {
        self.check(workspace).await?;
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let grant = added
            .iter_mut()
            .find(|g| g.plugin.as_str() == plugin)
            .ok_or_else(|| {
                PluginError::not_found(
                    NotFoundReason::NotAdded,
                    format!("plugin {plugin} is not added to workspace {workspace}"),
                )
            })?;
        self.record_programs(grant).await;
        let grant = grant.clone();
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        Ok(grant)
    }

    /// Records in `grant` how each of its granted programs stands now, and the usable ones'
    /// paths.
    pub(super) async fn record_programs(&self, grant: &mut PluginGrant) {
        let checks = self.check_programs(&grant.program_requirements()).await;
        grant.program_paths = recorded_paths(&checks);
        grant.program_checks = checks;
    }

    /// Records in `grant` how the program `name` stands now (an **Always allow** of one not
    /// recorded): no version is asked of it. The other programs' records stay.
    pub(super) async fn record_program(&self, grant: &mut PluginGrant, name: &str) {
        let Ok(requirement) = parse_program(name) else {
            return;
        };
        let checks = self.check_programs(&[requirement]).await;
        grant.program_paths.extend(recorded_paths(&checks));
        grant.program_checks.retain(|c| c.name != name);
        grant.program_checks.extend(checks);
    }

    /// How each of `requirements` stands on this machine now: found on the `PATH`, then its
    /// `--version` read, all through the host.
    pub(super) async fn check_programs(
        &self,
        requirements: &[ProgramRequirement],
    ) -> Vec<ProgramCheck> {
        if requirements.is_empty() {
            return Vec::new();
        }
        let names: Vec<String> = requirements.iter().map(|r| r.name.clone()).collect();
        let found = self.host.locate_programs(&names).await;
        let outputs = self.host.version_outputs(&found).await;
        requirements
            .iter()
            .map(|r| {
                judge(
                    r,
                    found.get(&r.name).cloned(),
                    outputs.get(&r.name).map(String::as_str),
                )
            })
            .collect()
    }
}
