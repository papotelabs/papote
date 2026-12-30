//! Which copy of a plugin a grant was given to ([`PluginGrant::place`]), and the one rule that
//! says whether the copy found now may run under it ([`fits`]).
//!
//! What a person grants, they grant to one plugin from one place, with the kind of code it had.
//! Another copy that takes its id, by whatever way (a reload, a new local folder, an install, a
//! restart), never runs under that grant: the grant is **held back** there, the plugin listed as
//! failed with the words of [`held_back_reason`], until the person removes it from the
//! workspace and adds it again. The host asks [`held_back`] for every grant it reads; the core
//! asks it through [`PluginHost::place_of`](super::PluginHost::place_of).
//!
//! Pure: the host says where the copy it found lives; nothing here reads the disk.

use super::added::PluginGrant;
use super::install::InstallOrigin;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use ts_rs::TS;

/// Where one copy of a plugin lives, as a grant records the copy it was given to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum GrantPlace {
    /// A plugin folder of a saved local folder source: the plugin's own folder, absolute.
    Folder {
        /// The folder, as the catalogue read it.
        path: String,
    },
    /// A plugin folder of a folder given at start (`--plugins-dir`, a debug build's repository
    /// `plugins/`): the dev loop's copies of the plugins Papote ships.
    Given {
        /// The folder, as the catalogue read it.
        path: String,
    },
    /// An installed copy, by where it was installed from.
    Installed {
        /// Where its version came from.
        origin: InstallOrigin,
    },
    /// Not known: a grant saved by an earlier Papote whose plugin was not on this computer at
    /// the first start after the update. No copy fits it.
    Unknown,
}

impl GrantPlace {
    /// The place of a plugin folder read in place: [`GrantPlace::Given`] when a folder given
    /// at start lists it, else [`GrantPlace::Folder`].
    pub fn folder(path: &Path, given: bool) -> Self {
        let path = path.to_string_lossy().into_owned();
        if given {
            GrantPlace::Given { path }
        } else {
            GrantPlace::Folder { path }
        }
    }

    /// The folder of a copy read in place.
    fn path(&self) -> Option<&str> {
        match self {
            GrantPlace::Folder { path } | GrantPlace::Given { path } => Some(path),
            _ => None,
        }
    }
}

/// The places the grants of each plugin record, by id, across every workspace: what the
/// catalogue reads at start to load, of two copies of one id, the one a grant was given to.
pub type GrantedPlaces = BTreeMap<String, Vec<GrantPlace>>;

/// Whether `a` and `b` name the same path as written, part by part: on Windows without
/// regard to case, as its file system compares names (`c:/p` is `C:/p`).
pub fn same_path(a: &Path, b: &Path) -> bool {
    if !cfg!(windows) {
        return a == b;
    }
    a.components().count() == b.components().count()
        && a.components()
            .zip(b.components())
            .all(|(x, y)| x.as_os_str().eq_ignore_ascii_case(y.as_os_str()))
}

/// Whether the copy found `now` may run under a grant given to the copy at `granted`. The one
/// rule:
///
/// - the same folder ([`same_path`]): yes, whether saved or given at start;
/// - `now` given at start: also any grant given at start or to an installed copy (the dev
///   loop's copies of the plugins Papote ships, a worktree preview), never one given to a
///   saved folder;
/// - `now` a saved folder: only a grant given to that folder;
/// - `now` installed: never a grant given to a folder. Installed against installed: the same
///   source id or the same signing key, the same file; a copy whose record was rebuilt from
///   the disk (`recovered`) fits any installed grant, and a grant recorded `recovered` fits only
///   such a copy;
/// - [`GrantPlace::Unknown`], either side: never.
pub fn fits(granted: &GrantPlace, now: &GrantPlace) -> bool {
    use GrantPlace::{Given, Installed, Unknown};
    if let (Some(a), Some(b)) = (granted.path(), now.path())
        && same_path(Path::new(a), Path::new(b))
    {
        return true;
    }
    match (granted, now) {
        (Unknown, _) | (_, Unknown) => false,
        (Given { .. } | Installed { .. }, Given { .. }) => true,
        (Installed { origin: a }, Installed { origin: b }) => installed_fits(a, b),
        _ => false,
    }
}

/// [`fits`] of an installed copy whose version came from `now` under a grant given to one
/// from `granted`.
fn installed_fits(granted: &InstallOrigin, now: &InstallOrigin) -> bool {
    use InstallOrigin::{File, Recovered, Source};
    match (granted, now) {
        (_, Recovered) => true,
        (
            Source {
                id,
                key_fingerprint,
            },
            Source {
                id: now_id,
                key_fingerprint: now_key,
            },
        ) => id == now_id || key_fingerprint == now_key,
        (File { path }, File { path: now_path }) => same_path(Path::new(path), Path::new(now_path)),
        _ => false,
    }
}

/// Why `grant` is not in force for the copy of its plugin found at `now`: the words of
/// [`held_back_reason`], or `None` when it fits. A grant that records no place yet (saved by an
/// earlier Papote, not looked at since) and a plugin no copy of which is found are not held
/// back here: the load records the first's place, and the second runs nothing.
pub fn held_back(grant: &PluginGrant, now: Option<&GrantPlace>) -> Option<String> {
    let (Some(granted), Some(now)) = (grant.place.as_ref(), now) else {
        return None;
    };
    (!fits(granted, now)).then(|| held_back_reason(granted, now))
}

/// The words a plugin held back shows: whom its permissions were given to, where this copy
/// comes from, and the way out.
pub fn held_back_reason(granted: &GrantPlace, now: &GrantPlace) -> String {
    format!(
        "its permissions here were given to {}, and {}: remove it from this workspace and add \
         it again to give them to this one",
        given_to(granted),
        this_copy(now)
    )
}

fn given_to(place: &GrantPlace) -> String {
    match place {
        GrantPlace::Folder { path } | GrantPlace::Given { path } => format!("the copy in {path}"),
        GrantPlace::Installed { origin } => match origin {
            InstallOrigin::File { path } => format!("the copy installed from the file {path}"),
            InstallOrigin::Source { id, .. } => format!("the copy installed from the source {id}"),
            InstallOrigin::Recovered => "an installed copy whose origin is not known".into(),
        },
        GrantPlace::Unknown => "a copy Papote did not find when it was updated".into(),
    }
}

fn this_copy(place: &GrantPlace) -> String {
    match place {
        GrantPlace::Folder { path } | GrantPlace::Given { path } => {
            format!("this copy is in {path}")
        }
        GrantPlace::Installed { origin } => match origin {
            InstallOrigin::File { path } => format!("this copy was installed from the file {path}"),
            InstallOrigin::Source { id, .. } => {
                format!("this copy was installed from the source {id}")
            }
            InstallOrigin::Recovered => {
                "this copy is installed and where it came from is not known".into()
            }
        },
        GrantPlace::Unknown => "where this copy comes from is not known".into(),
    }
}

#[cfg(test)]
#[path = "grant_place_tests.rs"]
mod tests;
