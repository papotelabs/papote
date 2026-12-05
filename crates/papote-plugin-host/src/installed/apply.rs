//! The changes of the installed store: an install planned then applied, **Undo**, and removal
//! from disk. All blocking (call them from `spawn_blocking`), each under the store's lock.
//!
//! **An install** ([`InstalledStore::apply`]):
//! 1. reads the package again and plans it; refused unless the plan is the one shown and has no
//!    problem;
//! 2. sets aside a folder already at `<id>/<version>/` (a Reinstall) in `.trash`;
//! 3. moves the package to `<id>/<version>/` (a rename; across volumes a copy through
//!    `.staging`, renamed in), and marks its files read-only;
//! 4. writes the record: the new version active, the one it replaced kept for Undo (a
//!    Reinstall keeps the previous one), any other dropped;
//! 5. then only removes what was set aside and the versions dropped.
//!
//! A failure in 2 to 4 puts the old folder back and removes the new one: the record and the
//! folders stay as they were. A failure in 5 is a warning; the next load sweeps it.

use super::tree::{copy_tree, mark_read_only, mark_writable, remove_tree, tree_sha256};
use super::{InstalledStore, STAGING, TRASH};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::Found;
use papote_core::plugin::install::{InstallOrigin, InstalledIndex, InstalledVersion};
use papote_core::plugin::install_plan::{
    InstallKind, InstallPlan, InstallRefusal, InstallScope, check_uninstall, dependent_problems,
    plan_install,
};
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Numbers the staging and trash folders of this process.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A package unpacked to a folder of its own, ready to be planned and installed. Step 2 (a
/// folder or a zip, row 202) makes one: a copy of the folder, or the zip unpacked, in a
/// temporary folder.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// The unpacked package: `plugin.json` at its root. An install **moves** it into the
    /// store when the two are on the same volume (else copies it): it is not there after.
    pub dir: PathBuf,
    /// Where it came from, recorded with the version.
    pub origin: InstallOrigin,
    /// The SHA-256 of the package file it was unpacked from (a zip), lowercase hex; `None`
    /// records the checksum of the unpacked tree instead.
    pub package_sha256: Option<String>,
}

/// What a change put in force.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// The plugin.
    pub plugin: PluginId,
    /// Its active version now.
    pub version: String,
    /// That version's folder: where the catalogue reads it.
    pub dir: PathBuf,
    /// What could not be cleaned up (left for the next load's sweep).
    pub warnings: Vec<String>,
}

/// Why a change of the installed store did not happen. Nothing changed on disk.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// A rule refused it.
    #[error(transparent)]
    Refused(#[from] InstallRefusal),
    /// The package cannot be read as a plugin.
    #[error("the package cannot be installed: {0}")]
    Package(String),
    /// The disk failed on the way; what was there is back in place.
    #[error("installing failed: {0}")]
    Disk(String),
}

fn disk(what: &str, e: impl std::fmt::Display) -> InstallError {
    InstallError::Disk(format!("{what}: {e}"))
}

impl InstalledStore {
    /// What installing `candidate` would do, checked against the record and `scope`. Moves
    /// nothing.
    pub fn plan(
        &self,
        candidate: &Candidate,
        scope: &InstallScope<'_>,
    ) -> Result<InstallPlan, InstallError> {
        let index = {
            let _hold = self.hold();
            self.read_or_recover().index
        };
        self.plan_over(&index, candidate, scope)
    }

    fn plan_over(
        &self,
        index: &InstalledIndex,
        candidate: &Candidate,
        scope: &InstallScope<'_>,
    ) -> Result<InstallPlan, InstallError> {
        let manifest = read_manifest(&candidate.dir)?;
        let checksum = match &candidate.package_sha256 {
            Some(sum) => sum.clone(),
            None => {
                tree_sha256(&candidate.dir).map_err(|e| InstallError::Package(e.to_string()))?
            }
        };
        let installed = index.get(manifest.id.as_str());
        let replaced = installed.and_then(|p| {
            let dir = self.version_dir(manifest.id.as_str(), &p.active).ok()?;
            read_manifest(&dir).ok()
        });
        Ok(plan_install(
            &manifest,
            checksum,
            installed,
            replaced.as_ref(),
            scope,
        ))
    }

    /// Installs `candidate` as `shown` said (a plan the person confirmed), at `now`. Refused
    /// with [`InstallRefusal::Changed`] when the package, read again, plans otherwise, and with
    /// [`InstallRefusal::Problems`] when the plan has some.
    pub fn apply(
        &self,
        candidate: &Candidate,
        shown: &InstallPlan,
        scope: &InstallScope<'_>,
        now: Timestamp,
    ) -> Result<Applied, InstallError> {
        let _hold = self.hold();
        let mut index = self.read_or_recover().index;
        let plan = self.plan_over(&index, candidate, scope)?;
        let plugin = plan.plugin.to_string();
        if plan != *shown {
            return Err(InstallRefusal::Changed { plugin }.into());
        }
        if !plan.can_apply() {
            return Err(InstallRefusal::Problems {
                plugin,
                problems: plan.problems,
            }
            .into());
        }
        let target = self.version_dir(&plugin, &plan.version)?;
        let parent = self.root.join(&plugin);
        std::fs::create_dir_all(&parent).map_err(|e| disk("cannot make the plugin's folder", e))?;
        let aside = self.set_aside(&target)?;
        // On a failure the package goes back where it was (when it was moved, not copied)
        // and the old folder back to its place.
        let put_back = |aside: &Option<PathBuf>, renamed: bool| {
            if renamed {
                let _ = mark_writable(&target);
            }
            if !(renamed && std::fs::rename(&target, &candidate.dir).is_ok()) {
                let _ = remove_tree(&target);
            }
            if let Some(old) = aside {
                let _ = std::fs::rename(old, &target);
            }
        };
        let renamed = match self.move_in(&candidate.dir, &target) {
            Ok(renamed) => renamed,
            Err(e) => {
                put_back(&aside, false);
                return Err(e);
            }
        };
        if let Err(e) = mark_read_only(&target) {
            put_back(&aside, renamed);
            return Err(disk("cannot mark the version read-only", e));
        }
        let pruned = record_install(&mut index, &plan, candidate, now);
        if let Err(e) = self.write_index(&index) {
            put_back(&aside, renamed);
            return Err(disk("cannot write the record", e));
        }
        let mut warnings = Vec::new();
        let gone = aside.into_iter().chain(
            pruned
                .iter()
                .filter_map(|v| self.version_dir(&plugin, v).ok()),
        );
        for dir in gone {
            if let Err(e) = remove_tree(&dir) {
                warnings.push(format!("cannot remove {}: {e}", dir.display()));
            }
        }
        Ok(Applied {
            plugin: plan.plugin,
            version: plan.version,
            dir: target,
            warnings,
        })
    }

    /// Moves a folder already at `target` into `.trash`; `None` when there is none.
    fn set_aside(&self, target: &Path) -> Result<Option<PathBuf>, InstallError> {
        if !target.exists() {
            return Ok(None);
        }
        let trash = self.root.join(TRASH);
        std::fs::create_dir_all(&trash).map_err(|e| disk("cannot set the old copy aside", e))?;
        let aside = trash.join(unique());
        std::fs::rename(target, &aside).map_err(|e| disk("cannot set the old copy aside", e))?;
        Ok(Some(aside))
    }

    /// Moves `from` to `target` (absent): a rename, else a copy through `.staging` renamed in,
    /// so `target` is never seen half copied. `true` when it was renamed.
    fn move_in(&self, from: &Path, target: &Path) -> Result<bool, InstallError> {
        if std::fs::rename(from, target).is_ok() {
            return Ok(true);
        }
        let staging = self.root.join(STAGING).join(unique());
        let copied = std::fs::create_dir_all(self.root.join(STAGING))
            .and_then(|()| copy_tree(from, &staging))
            .and_then(|()| std::fs::rename(&staging, target));
        copied.map(|()| false).map_err(|e| {
            let _ = remove_tree(&staging);
            disk("cannot move the package into place", e)
        })
    }

    /// **Undo**: the version kept goes back to being active, and the one active now is kept in
    /// its place (a second Undo goes forward again). Refused when the plugins found (`found`)
    /// require the active version at a range the kept one leaves.
    pub fn undo(&self, plugin: &str, found: &Found) -> Result<Applied, InstallError> {
        let _hold = self.hold();
        let mut index = self.read_or_recover().index;
        let not_installed = || InstallRefusal::NotInstalled {
            plugin: plugin.to_owned(),
        };
        let record = (index.plugins.iter_mut())
            .find(|(id, _)| id.as_str() == plugin)
            .map(|(_, p)| p)
            .ok_or_else(not_installed)?;
        let previous = record
            .previous
            .clone()
            .ok_or_else(|| InstallRefusal::NoPrevious {
                plugin: plugin.to_owned(),
            })?;
        let dir = self.version_dir(plugin, &previous)?;
        if !dir.join("plugin.json").is_file() {
            return Err(InstallError::Disk(format!(
                "version {previous} is no longer in {}",
                dir.display()
            )));
        }
        let problems = dependent_problems(plugin, &previous, found);
        if !problems.is_empty() {
            return Err(InstallRefusal::UndoBreaks {
                plugin: plugin.to_owned(),
                version: previous,
                problems,
            }
            .into());
        }
        let active = std::mem::replace(&mut record.active, previous.clone());
        record.previous = Some(active);
        self.write_index(&index)
            .map_err(|e| disk("cannot write the record", e))?;
        let id = PluginId::parse(plugin).map_err(InstallError::Package)?;
        Ok(Applied {
            plugin: id,
            version: previous,
            dir,
            warnings: Vec::new(),
        })
    }

    /// Removes `plugin` from disk, every version of it. Refused while `added_in` (the
    /// workspaces it is added to, from the store) is not empty. Returns what could not be
    /// removed now (swept at the next load: the record no longer names it).
    pub fn remove(
        &self,
        plugin: &str,
        added_in: Vec<WorkspaceSlug>,
    ) -> Result<Vec<String>, InstallError> {
        check_uninstall(plugin, added_in)?;
        let _hold = self.hold();
        let mut index = self.read_or_recover().index;
        let before = index.plugins.len();
        index.plugins.retain(|id, _| id.as_str() != plugin);
        if index.plugins.len() == before {
            return Err(InstallRefusal::NotInstalled {
                plugin: plugin.to_owned(),
            }
            .into());
        }
        self.write_index(&index)
            .map_err(|e| disk("cannot write the record", e))?;
        let dir = self.root.join(plugin);
        Ok(match remove_tree(&dir) {
            Ok(()) => Vec::new(),
            Err(e) => vec![format!(
                "cannot remove {}: {e}; the next start tries again",
                dir.display()
            )],
        })
    }
}

/// The checked manifest of the package in `dir`; its `papote` range is left to the plan.
fn read_manifest(dir: &Path) -> Result<Manifest, InstallError> {
    if !dir.join("plugin.json").is_file() {
        return Err(InstallError::Package(format!(
            "{} holds no plugin.json",
            dir.display()
        )));
    }
    crate::catalog::read_manifest(dir).map_err(InstallError::Package)
}

/// Puts `plan` in `index`: its version active, the one it replaced kept for Undo (a Reinstall
/// keeps the previous one), every other version dropped. Returns the versions dropped.
fn record_install(
    index: &mut InstalledIndex,
    plan: &InstallPlan,
    candidate: &Candidate,
    now: Timestamp,
) -> Vec<String> {
    let version = InstalledVersion {
        origin: candidate.origin.clone(),
        checksum: plan.checksum.clone(),
        installed_at: now,
    };
    let record = index.plugins.entry(plan.plugin.clone()).or_insert_with(|| {
        papote_core::plugin::install::InstalledPlugin {
            active: plan.version.clone(),
            previous: None,
            versions: Default::default(),
        }
    });
    if plan.kind != InstallKind::Reinstall {
        record.previous = plan.replaces.clone().filter(|v| *v != plan.version);
    }
    record.active = plan.version.clone();
    record.versions.insert(plan.version.clone(), version);
    let keep = |v: &String| *v == record.active || record.previous.as_ref() == Some(v);
    let dropped: Vec<String> = record
        .versions
        .keys()
        .filter(|v| !keep(v))
        .cloned()
        .collect();
    record.versions.retain(|v, _| keep(v));
    dropped
}

/// A folder name no other change of this server, nor of another, uses.
fn unique() -> String {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{n}", std::process::id())
}
