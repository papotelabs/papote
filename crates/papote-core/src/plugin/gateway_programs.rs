//! The gateway's side of a plugin's programs: finding them, reading their versions and recording
//! the result in the grant, when a plugin is added and by **Detect again**
//! ([`super::super::program_check`]; wiki: Plugin sandbox › Grants and recorded paths).

use super::super::added::PluginGrant;
use super::super::permissions::{ProgramRequirement, parse_program};
use super::super::program_check::{
    ProgramCheck, judge, recheck_checks, recheck_plan, recorded_paths,
};
use super::{GatewayError, PluginGateway};
use crate::ids::WorkspaceSlug;
use crate::plugin::in_force::InForce;

/// What the recheck at start did ([`PluginGateway::recheck_programs_at_start`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecheckReport {
    /// How many grants were rewritten.
    pub changed: usize,
    /// One line per workspace the recheck could not finish, to log.
    pub failures: Vec<String>,
}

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
        let grant = self.grant_to_widen(&mut added, workspace, plugin)?;
        self.record_programs(grant).await;
        let grant = grant.clone();
        self.store
            .set_added_plugins(workspace, added.clone())
            .await?;
        self.host.set_added(workspace, added);
        Ok(grant)
    }

    /// The **recheck at server start**, for every workspace and every added plugin with
    /// programs: a program not usable (or with no recorded path, or whose recorded file is gone)
    /// is found on the `PATH` again; one at a recorded path keeps that pin and only has its
    /// `--version` read again there ([`recheck_plan`]). A grant is written back (store, then
    /// host) only when its checks or paths changed. A failure for one workspace is returned in
    /// the report and the others go on. Meant to run in the background, after the server is up.
    pub async fn recheck_programs_at_start(&self) -> RecheckReport {
        let mut report = RecheckReport::default();
        let workspaces = match self.store.workspaces().await {
            Ok(w) => w,
            Err(e) => {
                report.failures.push(format!("listing workspaces: {e}"));
                return report;
            }
        };
        for workspace in workspaces {
            match self.recheck_workspace_programs(&workspace.slug).await {
                Ok(n) => report.changed += n,
                Err(e) => report
                    .failures
                    .push(format!("workspace {}: {e}", workspace.slug)),
            }
        }
        report
    }

    /// The recheck of one workspace's grants, under its hold; how many grants changed.
    async fn recheck_workspace_programs(
        &self,
        workspace: &WorkspaceSlug,
    ) -> Result<usize, GatewayError> {
        let _hold = self.hold(workspace)?;
        let mut added = self.store.added_plugins(workspace).await?;
        let mut changed = 0;
        for grant in &mut added {
            let requirements = grant.program_requirements();
            // A grant held back gets no program found for it.
            if requirements.is_empty() || self.host.held_back(grant).is_some() {
                continue;
            }
            let plan = recheck_plan(&requirements, &grant.program_paths, |p| p.exists());
            let located = self.host.locate_programs(&plan.locate).await;
            let mut to_read = plan.pinned.clone();
            to_read.extend(located.clone());
            let outputs = self.host.version_outputs(&to_read).await;
            let checks = recheck_checks(&requirements, &plan, &located, &outputs);
            let paths = recorded_paths(&checks);
            if checks != grant.program_checks || paths != grant.program_paths {
                grant.program_checks = checks;
                grant.program_paths = paths;
                changed += 1;
            }
        }
        if changed > 0 {
            self.store
                .set_added_plugins(workspace, added.clone())
                .await?;
            self.host.set_added(workspace, added);
        }
        Ok(changed)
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
        if let Ok(requirement) = parse_program(name) {
            self.record_requirement(grant, requirement).await;
        }
    }

    /// [`Self::record_program`] for a whole `requirement`: its version constraint is judged too,
    /// so a program the manifest wants at `>=2.38` is not recorded found at 2.30.
    pub(super) async fn record_requirement(
        &self,
        grant: &mut PluginGrant,
        requirement: ProgramRequirement,
    ) {
        let name = requirement.name.clone();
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
