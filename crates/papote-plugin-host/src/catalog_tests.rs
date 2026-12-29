// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;

/// A relative `--plugins-dir` gives absolute plugin folders: a wasm plugin's runner runs in
/// its folder and is handed `<folder>/<component>`, which a relative folder would make
/// relative to the folder twice.
#[test]
fn plugin_folders_are_absolute_when_the_folder_given_is_relative() {
    // `cargo test` runs in the package's folder.
    let (catalog, warnings) = Catalog::load(&[PathBuf::from("tests/fixtures/slow")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!catalog.entries.is_empty());
    for entry in &catalog.entries {
        assert!(entry.dir.is_absolute(), "{}", entry.dir.display());
        assert!(entry.dir.join("plugin.json").is_file());
    }
}

/// The count comes first, then one report per folder, numbered up to it.
#[test]
fn loading_reports_the_count_then_each_folder() {
    let mut seen = Vec::new();
    let (catalog, _) = Catalog::load_reporting(&[PathBuf::from("tests/fixtures/slow")], &mut |l| {
        seen.push(match l {
            Loading::Found { total } => (0, total, String::new()),
            Loading::Read {
                entry, done, total, ..
            } => (done, total, entry.key()),
            Loading::Shadowed { id, .. } => (0, 0, format!("shadowed {id}")),
        })
    });
    let n = catalog.entries.len();
    assert!(n > 0);
    assert_eq!(seen.len(), n + 1);
    assert_eq!(seen[0], (0, n, String::new()));
    for (i, (done, total, key)) in seen.iter().skip(1).enumerate() {
        assert_eq!((*done, *total), (i + 1, n));
        assert_eq!(key, &catalog.entries[i].key());
    }
}
