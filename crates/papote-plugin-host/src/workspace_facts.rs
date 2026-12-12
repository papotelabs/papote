//! The `workspaceHas` facts of the views: whether each path a contribution's `when` names exists
//! in the workspace's folder.
//!
//! A view is built on sync paths called from async handlers (the topic's snapshot, a plugin
//! added, a folder set), so reading the disk there would stall a tokio worker on a slow disk
//! or a network share. The facts are kept per folder: a path is read on the spot only the first
//! time a folder is asked about it; afterwards the kept fact is served and read again in the
//! background (at most once per [`REFRESH_EVERY`] per folder), and when a fact changed, the
//! views of the plugins that name paths are published again in each workspace on that folder.

use crate::added::path_exists;
use crate::host::{Host, lock};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::manifest::Manifest;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the facts of one folder are read again, at most.
const REFRESH_EVERY: Duration = Duration::from_secs(2);

/// The facts known of each folder.
pub(crate) type Facts = std::sync::Mutex<HashMap<PathBuf, Known>>;

/// What is known of one folder.
#[derive(Default)]
pub(crate) struct Known {
    paths: HashMap<String, bool>,
    /// When a background read last began; `None` before any.
    refreshed: Option<Instant>,
}

impl Host {
    /// For each path a `when.workspaceHas` of `m` names, whether it exists in `folder` (a path
    /// ending in `/` must be a folder). Without a folder every path is missing. Reads the disk
    /// only for a path never asked about in this folder; see the module.
    pub(crate) fn workspace_facts(
        &self,
        m: &Manifest,
        folder: Option<&Path>,
    ) -> BTreeMap<String, bool> {
        let paths: Vec<String> = m
            .contribute
            .whens()
            .flat_map(|w| w.workspace_paths())
            .cloned()
            .collect();
        let Some(folder) = folder.filter(|_| !paths.is_empty()) else {
            return paths.into_iter().map(|p| (p, false)).collect();
        };
        let (mut out, unknown) = {
            let mut all = lock(&self.inner.facts);
            let known = all.entry(folder.to_owned()).or_default();
            let mut out = BTreeMap::new();
            let mut unknown = Vec::new();
            for p in paths {
                match known.paths.get(&p) {
                    Some(&has) => {
                        out.insert(p, has);
                    }
                    None => unknown.push(p),
                }
            }
            (out, unknown)
        };
        if !unknown.is_empty() {
            let read: Vec<(String, bool)> = unknown
                .into_iter()
                .map(|p| {
                    let has = path_exists(folder, &p);
                    (p, has)
                })
                .collect();
            let mut all = lock(&self.inner.facts);
            let known = all.entry(folder.to_owned()).or_default();
            // Just read: no background read is needed before the next interval.
            known.refreshed = Some(Instant::now());
            for (p, has) in read {
                known.paths.insert(p.clone(), has);
                out.insert(p, has);
            }
        }
        self.refresh_facts(folder);
        out
    }

    /// Reads the facts of `folder` again in the background, unless that was begun within
    /// [`REFRESH_EVERY`] or there is no runtime; publishes again what changed.
    fn refresh_facts(&self, folder: &Path) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let paths: Vec<String> = {
            let mut all = lock(&self.inner.facts);
            let Some(known) = all.get_mut(folder) else {
                return;
            };
            if known
                .refreshed
                .is_some_and(|at| at.elapsed() < REFRESH_EVERY)
            {
                return;
            }
            known.refreshed = Some(Instant::now());
            known.paths.keys().cloned().collect()
        };
        let (host, folder) = (self.clone(), folder.to_owned());
        runtime.spawn(async move {
            let at = folder.clone();
            let read = tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|p| {
                        let has = path_exists(&at, &p);
                        (p, has)
                    })
                    .collect::<Vec<_>>()
            })
            .await;
            let Ok(read) = read else { return };
            let changed = {
                let mut all = lock(&host.inner.facts);
                let known = all.entry(folder.clone()).or_default();
                read.into_iter()
                    .filter(|(p, has)| known.paths.insert(p.clone(), *has) != Some(*has))
                    .count()
                    > 0
            };
            if changed {
                for ws in host.workspaces_on(&folder) {
                    host.publish_folder_views(&ws, false);
                }
            }
        });
    }

    /// The workspaces whose folder is `folder`.
    fn workspaces_on(&self, folder: &Path) -> Vec<WorkspaceSlug> {
        lock(&self.inner.folders)
            .iter()
            .filter(|(_, f)| f.as_path() == folder)
            .map(|(ws, _)| ws.clone())
            .collect()
    }
}

#[cfg(test)]
#[path = "workspace_facts_tests.rs"]
mod tests;
