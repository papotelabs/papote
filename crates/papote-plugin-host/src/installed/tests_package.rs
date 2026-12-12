//! A package read into a candidate: a zip with `plugin.json` at its root or in its one top
//! folder, a folder copied; and every refusal leaves no temporary folder behind.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::package::take_named;
use super::unzip::parts_of;
use super::{Incoming, InstalledStore, Limits};
use crate::files::sha256_file as file_sha256;
use crate::named_files::Named;
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_package::{InstallFromMode, PackageRefusal, UnsafeEntry};
use papote_core::plugin::install_plan::{InstallKind, InstallScope};
use papote_core::time::Timestamp;
use serde_json::json;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

const COPY: InstallFromMode = InstallFromMode::Copy;

fn manifest(version: &str) -> String {
    json!({ "id": "notes", "name": "Notes", "version": version, "api": 1 }).to_string()
}

/// A zip at `<dir>/<name>` of `entries` (name, text; a name ending in `/` is a folder).
fn zip(dir: &Path, name: &str, entries: &[(&str, &str)]) -> PathBuf {
    let path = dir.join(name);
    let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in entries {
        if name.ends_with('/') {
            w.add_directory(*name, options).unwrap();
        } else {
            w.start_file(*name, options).unwrap();
            w.write_all(bytes.as_bytes()).unwrap();
        }
    }
    w.finish().unwrap();
    path
}

fn incoming(tmp: &Path) -> Incoming {
    Incoming::new(&tmp.join("data"))
}

/// Whether `incoming` holds no candidate folder.
fn left_empty(incoming: &Incoming) -> bool {
    match std::fs::read_dir(incoming.root()) {
        Ok(mut d) => d.next().is_none(),
        Err(_) => true,
    }
}

#[test]
fn a_zip_with_plugin_json_at_its_root_is_read_with_its_checksum() {
    let tmp = tempfile::tempdir().unwrap();
    let m = manifest("1.0.0");
    let z = zip(
        tmp.path(),
        "notes.zip",
        &[("plugin.json", m.as_str()), ("views/", "")],
    );
    let inc = incoming(tmp.path());
    let package = inc.read(&z, COPY).unwrap();
    assert_eq!(package.manifest.id.as_str(), "notes");
    assert!(package.candidate.dir.join("plugin.json").is_file());
    assert!(
        !package.candidate.dir.join("views").exists(),
        "a folder plugin.json does not name stays behind"
    );
    assert_eq!(
        package.candidate.package_sha256,
        Some(file_sha256(&z).unwrap())
    );
    let InstallOrigin::File { path } = &package.candidate.origin else {
        panic!("{:?}", package.candidate.origin);
    };
    assert!(Path::new(path).is_absolute() && path.ends_with("notes.zip"));
    let staged = package.staged().to_owned();
    drop(package);
    assert!(
        !staged.exists(),
        "the candidate is removed with its package"
    );
}

#[test]
fn a_zip_with_one_top_folder_is_read_from_it() {
    let tmp = tempfile::tempdir().unwrap();
    let m = manifest("1.0.0");
    let z = zip(
        tmp.path(),
        "notes.zip",
        &[
            ("notes-1.0.0/plugin.json", m.as_str()),
            ("notes-1.0.0/a.txt", "a"),
        ],
    );
    let package = incoming(tmp.path()).read(&z, COPY).unwrap();
    assert!(package.candidate.dir.join("plugin.json").is_file());
    assert!(!package.candidate.dir.join("a.txt").exists());
}

#[test]
fn a_zip_without_plugin_json_where_it_belongs_holds_no_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let m = manifest("1.0.0");
    let cases: [&[(&str, &str)]; 3] = [
        &[("readme.txt", "hi")],
        &[("a/b/plugin.json", m.as_str())],
        &[("a/plugin.json", m.as_str()), ("b/plugin.json", m.as_str())],
    ];
    let inc = incoming(tmp.path());
    for (i, entries) in cases.iter().enumerate() {
        let z = zip(tmp.path(), &format!("{i}.zip"), entries);
        assert_eq!(inc.read(&z, COPY).unwrap_err(), PackageRefusal::NoManifest);
        assert!(left_empty(&inc), "case {i} left its candidate");
    }
}

#[test]
fn zip_slip_and_unsafe_names_are_refused_before_anything_is_written_outside() {
    let tmp = tempfile::tempdir().unwrap();
    let m = manifest("1.0.0");
    let inc = incoming(tmp.path());
    let cases = [
        ("../evil.txt", UnsafeEntry::Outside),
        ("a/../../evil.txt", UnsafeEntry::Outside),
        ("/evil.txt", UnsafeEntry::Outside),
        ("C:/evil.txt", UnsafeEntry::Outside),
        ("a:stream", UnsafeEntry::Outside),
        ("notes.txt:hidden", UnsafeEntry::BadName),
        ("a\\b.txt", UnsafeEntry::BadName),
        ("CON.txt", UnsafeEntry::BadName),
        ("dir/nul", UnsafeEntry::BadName),
        ("trailing. ", UnsafeEntry::BadName),
        // Names Windows cannot hold, refused on every OS so a package installs everywhere alike.
        ("a|b.js", UnsafeEntry::BadName),
        ("what?.txt", UnsafeEntry::BadName),
        ("views/*.js", UnsafeEntry::BadName),
        ("q\"uote.txt", UnsafeEntry::BadName),
        ("lt<gt>.txt", UnsafeEntry::BadName),
        ("tab\tname.txt", UnsafeEntry::BadName),
    ];
    for (i, &(name, kind)) in cases.iter().enumerate() {
        let z = zip(
            tmp.path(),
            &format!("{i}.zip"),
            &[("plugin.json", m.as_str()), (name, "x")],
        );
        let refused = inc.read(&z, COPY).unwrap_err();
        assert_eq!(
            refused,
            PackageRefusal::UnsafeEntry {
                entry: name.to_owned(),
                kind
            },
            "{name}"
        );
        assert!(left_empty(&inc), "{name} left its candidate");
    }
    assert!(!tmp.path().join("evil.txt").exists());
    assert!(!tmp.path().join("data/evil.txt").exists());
}

#[test]
fn names_are_split_into_plain_parts() {
    assert_eq!(parts_of("./a//b/").unwrap(), ["a", "b"]);
    assert_eq!(parts_of("com10.txt").unwrap(), ["com10.txt"]);
    assert_eq!(parts_of("COM1.log"), Err(UnsafeEntry::BadName));
    assert_eq!(parts_of("éé"), Ok(vec!["éé".to_owned()]));
}

#[test]
fn a_link_in_a_zip_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("link.zip");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default();
    w.start_file("plugin.json", options).unwrap();
    w.write_all(manifest("1.0.0").as_bytes()).unwrap();
    w.add_symlink("up", "../../..", options).unwrap();
    w.finish().unwrap();
    let refused = incoming(tmp.path()).read(&path, COPY).unwrap_err();
    assert_eq!(
        refused,
        PackageRefusal::UnsafeEntry {
            entry: "up".into(),
            kind: UnsafeEntry::Link
        }
    );
}

#[test]
fn an_oversized_zip_or_one_of_too_many_entries_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let m = manifest("1.0.0");
    let limits = Limits {
        bytes: 1000,
        entries: 3,
    };
    let inc = Incoming::with_limits(&tmp.path().join("data"), limits);
    let big = "x".repeat(2000);
    let z = zip(
        tmp.path(),
        "big.zip",
        &[("plugin.json", m.as_str()), ("big.bin", big.as_str())],
    );
    assert_eq!(
        inc.read(&z, COPY).unwrap_err(),
        PackageRefusal::TooLarge { limit: 1000 }
    );
    let many: Vec<String> = (0..4).map(|i| format!("{i}.txt")).collect();
    let refs: Vec<(&str, &str)> = many.iter().map(|n| (n.as_str(), "x")).collect();
    let z = zip(tmp.path(), "many.zip", &refs);
    assert_eq!(
        inc.read(&z, COPY).unwrap_err(),
        PackageRefusal::TooManyEntries { limit: 3 }
    );
    assert!(left_empty(&inc));
}

#[test]
fn a_file_that_is_not_a_zip_and_a_missing_path_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let inc = incoming(tmp.path());
    let not_zip = tmp.path().join("notes.zip");
    std::fs::write(&not_zip, "not a zip").unwrap();
    assert!(matches!(
        inc.read(&not_zip, COPY),
        Err(PackageRefusal::BadZip { .. })
    ));
    let missing = tmp.path().join("nothing");
    assert!(matches!(
        inc.read(&missing, COPY),
        Err(PackageRefusal::NotFound { .. })
    ));
    assert!(left_empty(&inc));
}

#[test]
fn a_folder_is_copied_and_left_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("notes");
    std::fs::create_dir_all(src.join("views")).unwrap();
    std::fs::write(src.join("plugin.json"), manifest("1.0.0")).unwrap();
    std::fs::write(src.join("README.md"), "x").unwrap();
    let package = incoming(tmp.path()).read(&src, COPY).unwrap();
    assert_eq!(package.candidate.package_sha256, None);
    assert!(package.candidate.dir.join("README.md").is_file());
    assert!(!package.candidate.dir.starts_with(&src));
    drop(package);
    assert!(src.join("plugin.json").is_file() && src.join("README.md").is_file());
}

#[test]
fn a_folder_without_plugin_json_or_too_big_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("empty");
    std::fs::create_dir_all(&src).unwrap();
    let inc = incoming(tmp.path());
    assert_eq!(
        inc.read(&src, COPY).unwrap_err(),
        PackageRefusal::NoManifest
    );
    std::fs::write(src.join("big.bin"), vec![0u8; 50]).unwrap();
    let limits = Limits {
        bytes: 10,
        entries: 10,
    };
    let named = [("big.bin".to_owned(), Named::default())].into();
    let refused = take_named(&src, &named, &tmp.path().join("copy"), limits).unwrap_err();
    assert_eq!(refused, PackageRefusal::TooLarge { limit: 10 });
    assert!(left_empty(&inc));
}

#[cfg(unix)]
#[test]
fn a_link_in_a_folder_is_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("notes");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("plugin.json"), manifest("1.0.0")).unwrap();
    std::os::unix::fs::symlink("/etc", src.join("etc")).unwrap();
    let package = incoming(tmp.path()).read(&src, COPY).unwrap();
    assert!(!package.candidate.dir.join("etc").exists());
}

#[test]
fn develop_mode_is_not_built_and_leftovers_are_swept() {
    let tmp = tempfile::tempdir().unwrap();
    let inc = incoming(tmp.path());
    let refused = inc.read(tmp.path(), InstallFromMode::Develop).unwrap_err();
    assert_eq!(
        refused,
        PackageRefusal::NotBuilt {
            mode: InstallFromMode::Develop
        }
    );
    std::fs::create_dir_all(inc.root().join("123-0/package")).unwrap();
    assert!(inc.sweep().is_empty());
    assert!(left_empty(&inc));
}

/// Plans `version` read from a zip over `store`.
fn plan_zip(store: &InstalledStore, tmp: &Path, version: &str) -> InstallKind {
    let m = manifest(version);
    let z = zip(
        tmp,
        &format!("{version}.zip"),
        &[("plugin.json", m.as_str())],
    );
    let package = incoming(tmp).read(&z, COPY).unwrap();
    let (found, local) = (Default::default(), Default::default());
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: "0.1.0",
        papote_range: None,
    };
    let plan = store.plan(&package.candidate, &scope).unwrap();
    assert_eq!(
        plan.checksum,
        package.candidate.package_sha256.clone().unwrap()
    );
    if plan.kind == InstallKind::New {
        store
            .apply(&package.candidate, &plan, &scope, Timestamp(1))
            .unwrap();
    }
    plan.kind
}

#[test]
fn the_same_version_plans_a_reinstall_and_an_older_one_a_downgrade() {
    let tmp = tempfile::tempdir().unwrap();
    let store = InstalledStore::new(&tmp.path().join("data"));
    assert_eq!(plan_zip(&store, tmp.path(), "1.0.0"), InstallKind::New);
    assert_eq!(
        plan_zip(&store, tmp.path(), "1.0.0"),
        InstallKind::Reinstall
    );
    assert_eq!(
        plan_zip(&store, tmp.path(), "0.9.0"),
        InstallKind::Downgrade
    );
    assert_eq!(plan_zip(&store, tmp.path(), "1.1.0"), InstallKind::Update);
}

#[test]
fn a_downloaded_zip_is_read_with_the_origin_given_and_leaves_nothing_once_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let incoming = incoming(tmp.path());
    let download = incoming.download().unwrap();
    let at = download.zip_path();
    let made = zip(
        tmp.path(),
        "made.zip",
        &[("plugin.json", &manifest("1.0.0"))],
    );
    std::fs::copy(&made, &at).unwrap();
    let origin = InstallOrigin::Source {
        id: "acme".into(),
        key_fingerprint: "4f9a".into(),
    };
    let package = incoming.read_download(download, origin.clone()).unwrap();
    assert_eq!(package.candidate.origin, origin);
    assert_eq!(
        package.candidate.package_sha256,
        Some(file_sha256(&made).unwrap())
    );
    assert!(!at.exists(), "the zip goes once unpacked");
    drop(package);
    assert!(left_empty(&incoming));

    let refused = incoming.download().unwrap();
    std::fs::write(refused.zip_path(), b"not a zip").unwrap();
    let e = incoming.read_download(refused, origin);
    assert!(matches!(e, Err(PackageRefusal::BadZip { .. })), "{e:?}");
    assert!(left_empty(&incoming));
}
