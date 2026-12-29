//! The files of a plugin folder its `plugin.json` names (wiki: Updates and distribution ›
//! Installing from a folder or a zip; Local folders): one list for the two copies made of a
//! plugin folder, so they never disagree on what a plugin is made of.
//!
//! - A **dev copy** ([`crate::devcopy`]) takes the files a start runs ([`Named::runs`]).
//! - An **installed copy** ([`crate::installed`]) takes every file of the list: what runs, what
//!   the store page and the agents show, and the conventional `README.md`, `GUIDE.md` and
//!   `THIRD-PARTY-NOTICES.txt` (the licences of what the package bundles). The
//!   rest of the folder (`.git/`, `target/`, `node_modules/`) stays behind.
//!
//! Paths are relative to the folder, `/`-separated, without a leading `./`, each once.

use crate::assets::agent_paths;
use papote_core::plugin::manifest::{BackendKind, Manifest, is_bare_program};
use papote_core::plugin::names::check_relative_path;
use std::collections::BTreeMap;
use std::path::Path;

/// Files taken when present though no key names them.
const CONVENTIONAL: [&str; 3] = ["README.md", "GUIDE.md", "THIRD-PARTY-NOTICES.txt"];

/// What a file of the list is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Named {
    /// A start needs it: `plugin.json`, the component or program and the argument files of
    /// a native backend, the views, the files of `ui`.
    pub runs: bool,
    /// The manifest names it outright, so a package without it is refused: all but a native
    /// argument (which may be a flag), an agent a pattern finds, `README.md` and `GUIDE.md`.
    pub required: bool,
}

/// The files of the folder `source` that `m` names, by path. Blocking: the optional ones are
/// looked for on disk.
pub(crate) fn named_files(source: &Path, m: &Manifest) -> BTreeMap<String, Named> {
    let mut out: BTreeMap<String, Named> = BTreeMap::new();
    let mut add = |path: &str, runs: bool, required: bool| {
        let path = path.replace('\\', "/");
        let entry = out
            .entry(path.trim_start_matches("./").to_owned())
            .or_default();
        entry.runs |= runs;
        entry.required |= required;
    };
    add("plugin.json", true, true);
    for (file, required) in backend_files(source, m) {
        add(file, true, required);
    }
    for view in m
        .contribute
        .views()
        .into_iter()
        .chain(m.contribute.frames())
        .chain(m.ui_files())
    {
        add(view, true, true);
    }
    for image in m.images() {
        add(image, false, true);
    }
    if let Some(guide) = &m.guide {
        add(guide, false, true);
    }
    for agent in m.agents.iter().filter(|p| !p.contains('*')) {
        add(agent, false, true);
    }
    for agent in agent_paths(source, &m.agents) {
        add(&agent, false, false);
    }
    for file in CONVENTIONAL.iter().filter(|f| source.join(f).is_file()) {
        add(file, false, false);
    }
    out
}

/// The files of `m`'s backend a start runs, each with whether the package must hold it: a wasm
/// component; a native program given as a path, and its arguments that are files of `source`
/// (not required: an argument may be a flag).
pub(crate) fn backend_files<'a>(source: &Path, m: &'a Manifest) -> Vec<(&'a str, bool)> {
    let Some(backend) = &m.backend else {
        return Vec::new();
    };
    match backend.kind() {
        BackendKind::Wasm => backend
            .component
            .iter()
            .map(|c| (c.as_str(), true))
            .collect(),
        BackendKind::Native => {
            let argv = backend.argv(std::env::consts::OS);
            let program = argv.first().filter(|p| !is_bare_program(p));
            let files = argv.iter().skip(1).filter(|arg| {
                check_relative_path(arg.trim_start_matches("./")).is_ok()
                    && source.join(arg).is_file()
            });
            let program = program.map(|p| (p.as_str(), true));
            program
                .into_iter()
                .chain(files.map(|a| (a.as_str(), false)))
                .collect()
        }
    }
}

/// The files of `source` a start of `m` runs: what a dev copy takes.
pub(crate) fn run_files(source: &Path, m: &Manifest) -> Vec<String> {
    named_files(source, m)
        .into_iter()
        .filter_map(|(path, named)| named.runs.then_some(path))
        .collect()
}

#[cfg(test)]
#[path = "named_files_tests.rs"]
mod tests;
