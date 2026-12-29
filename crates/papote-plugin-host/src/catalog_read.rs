//! Reading one plugin folder for the catalogue: its `plugin.json` parsed, then checked against
//! the files it names and the running Papote ([`read_entry`]), and listing the plugin folders
//! of the folders given ([`list_folders`]).

use super::Entry;
use papote_core::plugin::install::PluginOrigin;
use papote_core::plugin::manifest::{self, Manifest, PAPOTE_VERSION, is_bare_program};
use std::path::{Path, PathBuf};

/// Largest `plugin.json` read.
const MAX_MANIFEST: u64 = 1024 * 1024;

/// Every folder holding a `plugin.json`, in the order of `dirs`, sorted by name within each,
/// each beside the `dir` (made absolute) that lists it. A relative `dir` is made absolute
/// first; a folder that cannot be listed is a warning. A `dir` that holds a `plugin.json`
/// itself is one plugin's folder, and lists as itself only (a saved local folder source may be
/// the plugin's own folder).
pub(crate) fn list_folders(
    dirs: &[PathBuf],
    warnings: &mut Vec<String>,
) -> Vec<(PathBuf, PathBuf)> {
    let mut all = Vec::new();
    for dir in dirs {
        let dir = match std::path::absolute(dir) {
            Ok(dir) => dir,
            Err(e) => {
                warnings.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        let dir = &dir;
        if dir.join("plugin.json").is_file() {
            all.push((dir.clone(), dir.clone()));
            continue;
        }
        let list = match std::fs::read_dir(dir) {
            Ok(list) => list,
            Err(e) => {
                warnings.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        let mut folders: Vec<PathBuf> = list
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("plugin.json").is_file())
            .collect();
        folders.sort();
        all.extend(folders.into_iter().map(|f| (dir.clone(), f)));
    }
    all
}

/// The entry of one plugin folder, its manifest read and checked, its `papote` range against
/// this Papote included: one that leaves it out is not loadable (a **Reload** reads it again).
/// The id its `plugin.json` names is kept even when the entry is refused
/// ([`Entry::claimed`]), so the grant of that id finds where this copy lives.
pub(crate) fn read_entry(dir: &Path) -> Entry {
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parsed = parse_manifest(dir);
    let claimed = parsed.as_ref().ok().map(|m| m.id.clone());
    let manifest = parsed.and_then(|m| check_files(dir, m)).and_then(|m| {
        match m.papote_fault(PAPOTE_VERSION) {
            None => Ok(m),
            Some(fault) => Err(format!("plugin.json: {fault}")),
        }
    });
    Entry {
        dir: dir.to_owned(),
        folder,
        manifest,
        origin: PluginOrigin::default(),
        sources: Vec::new(),
        given: false,
        claimed,
    }
}

/// `dir`'s `plugin.json` read and checked by itself, before any file it names is looked for.
pub(crate) fn parse_manifest(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join("plugin.json");
    let bytes = crate::files::read_capped(&path, MAX_MANIFEST).map_err(|e| match e {
        crate::files::ReadError::TooLarge(_) => format!("plugin.json is over {MAX_MANIFEST} bytes"),
        crate::files::ReadError::Io(e) => e.to_string(),
    })?;
    let text = String::from_utf8(bytes).map_err(|_| "plugin.json is not UTF-8 text".to_owned())?;
    manifest::parse(&text).map_err(|e| e.to_string())
}

/// `dir`'s manifest checked against its folder too (views, backend, images), not against the
/// running Papote: a package's `papote` range is an install problem, not a refusal to read it.
pub(crate) fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    check_files(dir, parse_manifest(dir)?)
}

/// `m`, read from `dir`, checked against the files it names there.
fn check_files(dir: &Path, mut m: Manifest) -> Result<Manifest, String> {
    crate::assets::check(dir, &mut m);
    for view in m.contribute.views() {
        if !dir.join(view).is_file() {
            return Err(format!("plugin.json: view {view:?} does not exist"));
        }
    }
    for frame in m.contribute.frames() {
        if !dir.join(frame).is_file() {
            return Err(format!("plugin.json: frame {frame:?} does not exist"));
        }
    }
    for file in m.ui_files() {
        if !dir.join(file).is_file() {
            return Err(format!("plugin.json: ui file {file:?} does not exist"));
        }
    }
    if let Some(component) = m.backend.as_ref().and_then(|b| b.component.as_deref())
        && !dir.join(component).is_file()
    {
        return Err(format!(
            "plugin.json: backend component {component:?} does not exist"
        ));
    }
    if let Some(backend) = &m.backend {
        let program = backend.argv(std::env::consts::OS).first();
        if let Some(program) = program.filter(|p| !is_bare_program(p))
            && !dir.join(program).is_file()
        {
            return Err(format!(
                "plugin.json: backend program {program:?} does not exist"
            ));
        }
    }
    Ok(m)
}
