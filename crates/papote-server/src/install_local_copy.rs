//! An install, an update or an **Undo** refused while a local folder's copy holds the plugin's
//! id ([`InstallProblem::LocalCopy`]): the person's grants of that id were given to the
//! folder's copy, and an installed copy never runs under them. Read from the catalogue as it is
//! now, at the plan and again at the install, so a folder added between the two is seen.
//!
//! One exception: a folder given at start (`--plugins-dir`, the dev loop's `plugins/`)
//! shadowing a plugin that is installed already may have that installed copy updated, put back
//! or reinstalled, as before; a new install under its id is refused.

use crate::install_methods::refused;
use crate::methods::App;
use crate::rpc::RpcError;
use papote_core::plugin::grant_place::GrantPlace;
use papote_core::plugin::install_package::InstallRefusalData;
use papote_core::plugin::install_plan::{InstallKind, InstallPlan, InstallProblem, InstallRefusal};
use papote_core::plugin::refusal::PluginRef;

impl App {
    /// The problem a local copy of `plugin` makes for installing it now; `installed` when the
    /// plugin is installed already (an update, a reinstall, a downgrade, an **Undo**).
    pub(crate) fn local_copy(&self, plugin: &str, installed: bool) -> Option<InstallProblem> {
        let folder = match self.plugins.place_of(plugin)? {
            GrantPlace::Folder { path } => path,
            GrantPlace::Given { path } if !installed => path,
            _ => return None,
        };
        Some(InstallProblem::LocalCopy {
            plugin: PluginRef::of(&self.plugins.found(), plugin),
            folder,
        })
    }

    /// `plan` with the local copy's problem added when one holds its id.
    pub(crate) fn with_local_copy(&self, mut plan: InstallPlan) -> InstallPlan {
        let installed = plan.kind != InstallKind::New;
        plan.problems
            .extend(self.local_copy(plan.plugin.as_str(), installed));
        plan
    }

    /// Refuses, as a plan with problems is, an install or an **Undo** of `plugin` while a
    /// local copy holds its id.
    pub(crate) fn refuse_local_copy(&self, plugin: &str, installed: bool) -> Result<(), RpcError> {
        let Some(problem) = self.local_copy(plugin, installed) else {
            return Ok(());
        };
        let why = InstallRefusal::Problems {
            plugin: plugin.to_owned(),
            problems: vec![problem],
        };
        Err(refused(why.to_string(), InstallRefusalData::Rule(why)))
    }
}
