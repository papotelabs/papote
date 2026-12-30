//! The plugins the binary loads at start: the local folders (`--plugins-dir`, else in a debug
//! build the repository's `plugins/`), the saved local folder sources, then the plugins
//! installed under the app data folder, a plugin of the local folders shadowing an installed
//! one of its id. One of a saved source is refused for an installed id, unless the grants
//! recorded were given to the folder's copy and none to the installed one: then the folder's
//! is loaded, and the installed copy never runs under them ([`granted_places`]; wiki: Updates
//! and distribution › Installed plugins). Each is told to the boot screen and logged on stderr
//! as it is read.

use crate::boot_out::BootOut;
use papote_core::plugin::grant_place::GrantedPlaces;
use papote_core::store::Store;
use papote_plugin_host::{Catalog, InstalledStore, Loading};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The copies every workspace's grants were given to, by plugin id, read from `store` before
/// the plugins are: of a saved folder's plugin and an installed one of the same id, the one
/// loaded is the one granted ([`Catalog::load_sources`]). A workspace that cannot be read
/// records nothing, which keeps the installed copy, as before places were recorded.
pub async fn granted_places(store: &dyn Store) -> GrantedPlaces {
    let mut places = GrantedPlaces::new();
    let workspaces = match store.workspaces().await {
        Ok(workspaces) => workspaces,
        Err(e) => {
            eprintln!("papote-server: plugins: the workspaces could not be read: {e}");
            return places;
        }
    };
    for workspace in workspaces {
        match store.added_plugins(&workspace.slug).await {
            Ok(added) => {
                for grant in added {
                    let id = grant.plugin.to_string();
                    places.entry(id).or_default().extend(grant.place);
                }
            }
            Err(e) => eprintln!(
                "papote-server: plugins: the plugins of {} could not be read: {e}",
                workspace.slug
            ),
        }
    }
    places
}

/// Reads the local plugin folders `given` (see [`plugin_dirs`]) and the enabled saved local
/// folder sources `saved` after them (wiki: Updates and distribution › Local folders), then
/// the plugins installed in `installed`, of a saved folder's plugin and an installed one of
/// the same id the one `granted` records, telling `boot` the count, then each plugin as it is
/// read; the same goes to the log on stderr, with the warnings of the load. Fails only when
/// the blocking task does.
pub async fn load_plugins(
    given: &[PathBuf],
    saved: &[PathBuf],
    installed: Arc<InstalledStore>,
    granted: GrantedPlaces,
    boot: BootOut,
) -> Result<Catalog, tokio::task::JoinError> {
    let (dirs, saved) = (plugin_dirs(given), saved.to_vec());
    let (catalog, warnings) = tokio::task::spawn_blocking(move || {
        // A saved source's plugin takes an installed plugin's id only when it was granted and
        // that one was not; a folder given (the dev loop's `plugins/`) shadows it.
        Catalog::load_sources(&dirs, &saved, Some(&installed), &granted, &mut |loading| {
            match loading {
                Loading::Found { total } => {
                    boot.log(format_args!("{total} to load"));
                    boot.progress(0, total);
                }
                Loading::Read {
                    entry,
                    took,
                    done,
                    total,
                } => {
                    let ms = took.as_millis();
                    let line = match &entry.manifest {
                        Ok(m) => format!("{} {} found ({ms} ms)", m.id, m.version),
                        Err(e) => format!("folder {} refused: {e}", entry.folder),
                    };
                    eprintln!("papote-server: plugin {line} in {}", entry.dir.display());
                    boot.log(&line);
                    boot.progress(done, total);
                }
                Loading::Shadowed {
                    id,
                    version,
                    done,
                    total,
                } => {
                    let line = format!("installed {id} {version} shadowed by a local folder");
                    eprintln!("papote-server: plugin {line}");
                    boot.log(&line);
                    boot.progress(done, total);
                }
            }
        })
    })
    .await?;
    for w in warnings {
        eprintln!("papote-server: plugins: {w}");
    }
    Ok(catalog)
}

/// The local plugin folders: those given, else in a debug build the repository's `plugins/`;
/// each made absolute and clean ([`clean_dir`]), so the folder the catalogue reads is the one
/// its `plugin.sources` row shows.
pub fn plugin_dirs(given: &[PathBuf]) -> Vec<PathBuf> {
    if !given.is_empty() || !cfg!(debug_assertions) {
        return given.iter().map(|d| clean_dir(d)).collect();
    }
    let repo = clean_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins"));
    if repo.is_dir() {
        vec![repo]
    } else {
        Vec::new()
    }
}

/// `dir` absolute, without `.` or `..` (`crates/papote-server/../../plugins` reads
/// `plugins`), lexically: not `canonicalize`, whose Windows form is `\\?\C:\…`, and a folder
/// that is not there yet is cleaned too. A path that cannot be made absolute (no current
/// folder) is only cleaned.
pub fn clean_dir(dir: &Path) -> PathBuf {
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut clean = PathBuf::new();
    for part in dir.components() {
        match part {
            Component::CurDir => {}
            // `..` of a root stays the root, as the system reads it.
            Component::ParentDir => match clean.components().next_back() {
                Some(Component::Normal(_)) => {
                    clean.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                Some(Component::CurDir | Component::ParentDir) | None => clean.push(part),
            },
            other => clean.push(other),
        }
    }
    clean
}

#[cfg(test)]
#[path = "plugin_loading_tests.rs"]
mod tests;
