//! What a package takes: only the files `plugin.json` names, from a folder and a zip alike; a
//! named file missing refuses it; a Finder zip's litter is ignored; and the manifest's
//! `papote` range is an install problem, and makes the plugin not loadable.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{Incoming, InstalledStore};
use crate::catalog::read_entry;
use papote_core::plugin::install_package::{InstallFromMode, PackageRefusal};
use papote_core::plugin::install_plan::{InstallProblem, InstallScope};
use papote_core::plugin::manifest::PAPOTE_VERSION;
use serde_json::{Value, json};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

const COPY: InstallFromMode = InstallFromMode::Copy;

/// A plugin naming a wasm component, a view, a logo, a screenshot, a guide and an agent.
fn manifest(extra: Value) -> String {
    let mut m = json!({ "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "dist/notes.wasm" },
        "contribute": { "shell.tab": [{ "id": "t", "title": "T", "view": "views/tab.js" }] },
        "logo": "logo.svg",
        "screenshots": [{ "path": "shots/one.png", "caption": "One" }],
        "guide": "docs/guide.md",
        "agents": ["agents/*.md"] });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    m.to_string()
}

const NAMED: [&str; 8] = [
    "plugin.json",
    "dist/notes.wasm",
    "views/tab.js",
    "logo.svg",
    "shots/one.png",
    "docs/guide.md",
    "agents/review.md",
    "README.md",
];
const LEFT_BEHIND: [&str; 5] = [
    ".git/HEAD",
    "target/debug/notes.wasm",
    "node_modules/x/index.js",
    "notes.txt",
    "agents/review.txt",
];

/// A dev folder at `<dir>/notes`: the named files, `plugin.json` holding `text`, and the rest.
fn dev_folder(dir: &Path, text: &str) -> PathBuf {
    let src = dir.join("notes");
    for file in NAMED.iter().chain(&LEFT_BEHIND) {
        let path = src.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }
    std::fs::write(src.join("plugin.json"), text).unwrap();
    src
}

/// A zip at `<dir>/<name>` of every file under `folder`, inside `top/` when given, with `extra`
/// entries.
fn zip_of(dir: &Path, name: &str, folder: &Path, top: &str, extra: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default();
    for file in NAMED.iter().chain(&LEFT_BEHIND) {
        w.start_file(format!("{top}{file}"), options).unwrap();
        w.write_all(&std::fs::read(folder.join(file)).unwrap())
            .unwrap();
    }
    for entry in extra {
        w.start_file(*entry, options).unwrap();
        w.write_all(b"litter").unwrap();
    }
    w.finish().unwrap();
    path
}

fn assert_only_named(dir: &Path) {
    for file in NAMED {
        assert!(dir.join(file).is_file(), "{file} is taken");
    }
    for file in LEFT_BEHIND {
        assert!(!dir.join(file).exists(), "{file} stays behind");
    }
    for folder in [".git", "target", "node_modules"] {
        assert!(!dir.join(folder).exists(), "{folder}/ stays behind");
    }
}

#[test]
fn a_folder_copy_takes_only_the_files_plugin_json_names() {
    let tmp = tempfile::tempdir().unwrap();
    let src = dev_folder(tmp.path(), &manifest(json!({})));
    let package = Incoming::new(&tmp.path().join("data"))
        .read(&src, COPY)
        .unwrap();
    assert_only_named(&package.candidate.dir);
    assert!(
        src.join(".git/HEAD").is_file(),
        "the folder is left as it was"
    );
}

#[test]
fn a_zip_of_a_dev_folder_takes_the_same_files() {
    let tmp = tempfile::tempdir().unwrap();
    let src = dev_folder(tmp.path(), &manifest(json!({})));
    let inc = Incoming::new(&tmp.path().join("data"));
    for (name, top) in [("root.zip", ""), ("top.zip", "notes-1.0.0/")] {
        let z = zip_of(tmp.path(), name, &src, top, &[]);
        let package = inc.read(&z, COPY).unwrap();
        assert_only_named(&package.candidate.dir);
    }
}

#[test]
fn a_named_file_missing_refuses_the_package_and_names_it() {
    let tmp = tempfile::tempdir().unwrap();
    let inc = Incoming::new(&tmp.path().join("data"));
    for missing in [
        "views/tab.js",
        "dist/notes.wasm",
        "logo.svg",
        "docs/guide.md",
    ] {
        let src = dev_folder(tmp.path(), &manifest(json!({})));
        std::fs::remove_file(src.join(missing)).unwrap();
        assert_eq!(
            inc.read(&src, COPY).unwrap_err(),
            PackageRefusal::MissingFile {
                path: missing.to_owned()
            }
        );
        std::fs::remove_dir_all(&src).unwrap();
    }
    let src = dev_folder(tmp.path(), &manifest(json!({})));
    std::fs::remove_file(src.join("README.md")).unwrap();
    std::fs::remove_file(src.join("agents/review.md")).unwrap();
    assert!(
        inc.read(&src, COPY).is_ok(),
        "README.md and what a pattern finds are taken only when there"
    );
    assert!(std::fs::read_dir(inc.root()).unwrap().next().is_none());
}

#[test]
fn a_finder_zip_is_read_without_its_litter() {
    let tmp = tempfile::tempdir().unwrap();
    let src = dev_folder(tmp.path(), &manifest(json!({})));
    let inc = Incoming::new(&tmp.path().join("data"));
    let litter = [
        "__MACOSX/notes-1.0.0/._plugin.json",
        "__MACOSX/._notes-1.0.0",
        "notes-1.0.0/.DS_Store",
        "notes-1.0.0/views/.DS_Store",
        ".DS_Store",
    ];
    let z = zip_of(tmp.path(), "finder.zip", &src, "notes-1.0.0/", &litter);
    let package = inc.read(&z, COPY).unwrap();
    assert_only_named(&package.candidate.dir);
    let unzipped = package.staged().join("unzipped");
    assert!(!unzipped.join("__MACOSX").exists());
    assert!(!unzipped.join("notes-1.0.0/.DS_Store").exists());
}

#[test]
fn a_papote_range_that_leaves_this_papote_out_blocks_the_install() {
    let tmp = tempfile::tempdir().unwrap();
    let src = dev_folder(tmp.path(), &manifest(json!({ "papote": ">=99.0" })));
    let package = Incoming::new(&tmp.path().join("data"))
        .read(&src, COPY)
        .unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    let (found, local) = (Default::default(), Default::default());
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: PAPOTE_VERSION,
        papote_range: None,
    };
    let plan = store.plan(&package.candidate, &scope).unwrap();
    assert_eq!(
        plan.problems,
        [InstallProblem::Incompatible {
            papote: PAPOTE_VERSION.into(),
            range: ">=99.0".into()
        }]
    );
}

#[test]
fn a_papote_range_that_leaves_this_papote_out_is_not_loadable() {
    let tmp = tempfile::tempdir().unwrap();
    let src = dev_folder(tmp.path(), &manifest(json!({ "papote": ">=99.0" })));
    let fault = read_entry(&src).manifest.unwrap_err();
    assert_eq!(
        fault,
        format!("plugin.json: it needs Papote >=99.0, and this is {PAPOTE_VERSION}")
    );
    std::fs::write(
        src.join("plugin.json"),
        manifest(json!({ "papote": format!("={PAPOTE_VERSION}") })),
    )
    .unwrap();
    assert!(read_entry(&src).manifest.is_ok());
}
