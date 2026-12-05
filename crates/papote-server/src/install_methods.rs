//! `plugin.installPlan`, `plugin.install`, `plugin.undoInstall` and `plugin.uninstall`:
//! installing a plugin from a folder or a zip, going back to the version kept, and removing it
//! from disk (wiki: Updates and distribution › Installing from a folder or a zip). Instance-wide:
//! no workspace. Adding the plugin to a workspace stays `plugin.add`.
//!
//! - `plugin.installPlan` `{ path, mode }` reads the package into a temporary candidate
//!   ([`papote_plugin_host::installed::Incoming`]) and plans it; the candidate is kept under
//!   the plan's id ([`crate::install_pending`]).
//! - `plugin.install` `{ planId }` applies that plan, exactly as shown: refused `changed` when
//!   the plugins found changed meanwhile so that the plan would differ.
//! - Each change then takes effect at once: the catalogue entry is swapped, a running plugin
//!   restarted from its new version where it is added
//!   ([`papote_core::plugin::gateway::PluginGateway::installed_changed`]), and every window
//!   told `plugin.installedChanged`, plus `plugin.reloaded` when what runs changed. What the
//!   new version asks for beyond a workspace's grant is answered (`ungranted`), for
//!   `plugin.grantNew`.
//!
//! A refusal is `-32002` with `InstallRefusalData`: a rule's ([`InstallRefusal`], `reason`
//! `problems`, `changed`, `not-installed`, `no-previous`, `undo-breaks`, `in-use`) or the
//! package's ([`PackageRefusal`], `no-manifest`, `unsafe-entry`, `too-large`, `not-built`,
//! `plan-expired`…). A disk failure is `-32603`; nothing was changed.

use crate::error_data::data;
use crate::install_pending::Pending;
use crate::install_rpc::{
    PluginInstallParams, PluginInstallPlanParams, PluginInstallPlanResult, PluginInstallResult,
    PluginUndoInstallParams, PluginUninstallParams, PluginUninstallResult,
};
use crate::installed_methods::InstalledPlugins;
use crate::methods::App;
use crate::plugin_rpc::PluginAssetResult;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::plugin::added::Found;
use papote_core::plugin::auto_update::PluginAutoUpdated;
use papote_core::plugin::granted_roots::is_network_path;
use papote_core::plugin::install_package::{
    InstallRefusalData, InstalledChange, InstalledNow, PackageRefusal, PluginInstalledChanged,
};
use papote_core::plugin::install_plan::{InstallPlan, InstallRefusal, InstallScope};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::reload::{PluginReloaded, UngrantedPermissions};
use papote_plugin_host::installed::{Applied, InstallError, Package};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;

impl From<PackageRefusal> for RpcError {
    fn from(e: PackageRefusal) -> Self {
        refused(e.to_string(), InstallRefusalData::Package(e))
    }
}

impl From<InstallError> for RpcError {
    fn from(e: InstallError) -> Self {
        match e {
            InstallError::Refused(r) => refused(r.to_string(), InstallRefusalData::Rule(r)),
            InstallError::Package(message) => PackageRefusal::Manifest { message }.into(),
            InstallError::Disk(_) => RpcError::new(codes::INTERNAL, e.to_string()),
        }
    }
}

pub(crate) fn refused(message: String, why: InstallRefusalData) -> RpcError {
    RpcError {
        code: codes::CONFLICT,
        message,
        data: data(&why),
    }
}

fn joined(e: tokio::task::JoinError) -> RpcError {
    RpcError::new(codes::INTERNAL, e.to_string())
}

/// Runs `job` on the blocking threads: the installed store and the package reader block.
pub(crate) async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, RpcError> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(job).await.map_err(joined)?
}

/// The scope of a plan or an install: the plugins found now, this Papote, and the `papote`
/// range of a source's record (none for a file).
pub(crate) fn scope<'a>(
    found: &'a Found,
    local: &'a BTreeSet<String>,
    papote_range: Option<&'a str>,
) -> InstallScope<'a> {
    InstallScope {
        found,
        local,
        papote_version: PAPOTE_VERSION,
        papote_range,
    }
}

/// The Papote version plans are checked against.
pub(crate) const PAPOTE_VERSION: &str = env!("CARGO_PKG_VERSION");

impl App {
    pub(crate) fn installed_plugins(&self) -> Result<InstalledPlugins, RpcError> {
        self.installed.clone().ok_or_else(|| {
            RpcError::new(
                codes::INTERNAL,
                "this server has no app data folder to install plugins into",
            )
        })
    }

    pub(crate) async fn plugin_install_plan(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginInstallPlanParams = parse_params(params)?;
        // Before any file system call: touching `\\host\share` makes Windows send NTLM
        // credentials to that host.
        if is_network_path(&p.path) {
            return Err(RpcError::new(
                codes::INVALID_PARAMS,
                format!(
                    "path {:?} is a network (UNC) path, which is not accepted",
                    p.path
                ),
            ));
        }
        let installed = self.installed_plugins()?;
        let found = self.plugins.found();
        let (package, plan) = blocking(move || {
            let package = installed.incoming.read(&PathBuf::from(&p.path), p.mode)?;
            let scope = scope(&found, &installed.local, None);
            let plan = installed.store.plan(&package.candidate, &scope)?;
            Ok((package, plan))
        })
        .await?;
        to_json(self.keep_plan(package, plan, None))
    }

    /// Keeps `package` and its `plan` (made with `papote_range`) for `plugin.install`, and
    /// answers what the install view shows of them.
    pub(crate) fn keep_plan(
        &self,
        package: Package,
        plan: InstallPlan,
        papote_range: Option<String>,
    ) -> PluginInstallPlanResult {
        let details = self
            .plugins
            .package_details(&package.manifest, package.agents.clone());
        let logo = match (&package.logo, &package.manifest.logo) {
            (Some(asset), Some(path)) => Some(PluginAssetResult {
                path: path.clone(),
                mime: asset.mime.to_owned(),
                data: STANDARD.encode(&asset.bytes),
            }),
            _ => None,
        };
        let origin = package.candidate.origin.clone();
        let (plan_id, expires_at) = self.installs.keep(Pending {
            package,
            plan: plan.clone(),
            papote_range,
        });
        PluginInstallPlanResult {
            plan_id,
            expires_at,
            plan,
            details,
            logo,
            origin,
        }
    }

    pub(crate) async fn plugin_install(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginInstallParams = parse_params(params)?;
        let pending = self
            .installs
            .take(&p.plan_id)
            .ok_or(PackageRefusal::PlanExpired)?;
        to_json(&self.apply_pending(pending, None).await?)
    }

    /// Applies `pending` exactly as planned and puts it in force, one change at a time
    /// ([`crate::install_pending::PendingInstalls::one_change`]). An update the auto-update
    /// policy applies passes `auto`, sent as `plugin.autoUpdated` before
    /// `plugin.installedChanged`.
    pub(crate) async fn apply_pending(
        &self,
        pending: Pending,
        auto: Option<&PluginAutoUpdated>,
    ) -> Result<PluginInstallResult, RpcError> {
        let installed = self.installed_plugins()?;
        let _one = self.installs.one_change().await;
        let kind = pending.plan.kind;
        let (found, now) = (self.plugins.found(), self.installs.now());
        let (applied, now) = blocking(move || {
            let range = pending.papote_range.as_deref();
            let scope = scope(&found, &installed.local, range);
            let candidate = &pending.package.candidate;
            let applied = installed
                .store
                .apply(candidate, &pending.plan, &scope, now)?;
            // The candidate's folder goes with the plan, here off the async threads.
            drop(pending);
            let now = installed_now(&installed, &applied)?;
            Ok((applied, now))
        })
        .await?;
        if let Some(auto) = auto {
            self.hub.plugin_auto_updated(auto);
        }
        let ungranted = self
            .put_in_force(&applied.plugin, Some(now), InstalledChange::Installed)
            .await?;
        Ok(PluginInstallResult {
            plugin: applied.plugin,
            version: applied.version,
            kind: Some(kind),
            ungranted,
            warnings: applied.warnings,
        })
    }

    pub(crate) async fn plugin_undo_install(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginUndoInstallParams = parse_params(params)?;
        let installed = self.installed_plugins()?;
        let _one = self.installs.one_change().await;
        let found = self.plugins.found();
        let (applied, now) = blocking(move || {
            let applied = installed.store.undo(&p.plugin, &found)?;
            let now = installed_now(&installed, &applied)?;
            Ok((applied, now))
        })
        .await?;
        let ungranted = self
            .put_in_force(&applied.plugin, Some(now), InstalledChange::Undone)
            .await?;
        to_json(&PluginInstallResult {
            plugin: applied.plugin,
            version: applied.version,
            kind: None,
            ungranted,
            warnings: applied.warnings,
        })
    }

    pub(crate) async fn plugin_uninstall(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginUninstallParams = parse_params(params)?;
        let installed = self.installed_plugins()?;
        let not_installed = || -> RpcError {
            InstallError::from(InstallRefusal::NotInstalled {
                plugin: p.plugin.clone(),
            })
            .into()
        };
        let id = PluginId::parse(&p.plugin).map_err(|_| not_installed())?;
        // Held until the removal is in force: no `plugin.add` between the check and then.
        let hold = self.plugins.hold_for_uninstall(&id).await?;
        let added_in = hold.added_in.clone();
        let plugin = id.to_string();
        let warnings = blocking(move || Ok(installed.store.remove(&plugin, added_in)?)).await?;
        self.put_in_force(&id, None, InstalledChange::Uninstalled)
            .await?;
        drop(hold);
        to_json(&PluginUninstallResult { warnings })
    }

    /// Swaps `plugin`'s catalogue entry for `now` and puts it in force, then tells every
    /// window. Answers what the new version asks for beyond each workspace's grant.
    async fn put_in_force(
        &self,
        plugin: &PluginId,
        now: Option<InstalledNow>,
        change: InstalledChange,
    ) -> Result<Vec<UngrantedPermissions>, RpcError> {
        let version = now.as_ref().map(|n| n.record.active.clone());
        let reload = self.plugins.installed_changed(plugin, now).await?;
        if reload.is_some() {
            self.hub.plugin_reloaded(&PluginReloaded {
                plugin: plugin.clone(),
            });
        }
        self.hub.plugin_installed_changed(&PluginInstalledChanged {
            plugin: plugin.clone(),
            change,
            version,
        });
        self.spawn_announce_updates();
        Ok(reload.map(|r| r.ungranted).unwrap_or_default())
    }
}

/// What the host is told after `applied`: its folder and its record as written.
fn installed_now(
    installed: &InstalledPlugins,
    applied: &Applied,
) -> Result<InstalledNow, RpcError> {
    let record = installed
        .store
        .record(applied.plugin.as_str())
        .ok_or_else(|| {
            RpcError::new(
                codes::INTERNAL,
                format!("{} is not in the record after the change", applied.plugin),
            )
        })?;
    Ok(InstalledNow {
        dir: applied.dir.clone(),
        record,
    })
}
