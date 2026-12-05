//! The rules of the backend design that a compiler does not check.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The repository: from `CARGO_MANIFEST_DIR` as cargo sets it when the test runs, so a test
/// binary built in a shared `target/` checks the checkout that runs it, not the one that built
/// it. The path baked in at build time is the fallback for a binary run by hand.
fn root() -> PathBuf {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    manifest.join("../..")
}

/// Crates that do IO (network, files, SQLite, processes, OS randomness, async runtimes).
const IO_CRATES: &[&str] = &[
    "tokio",
    "mio",
    "socket2",
    "async-std",
    "smol",
    "reqwest",
    "hyper",
    "h2",
    "ureq",
    "tungstenite",
    "tokio-tungstenite",
    "rusqlite",
    "libsqlite3-sys",
    "sqlx",
    "process-wrap",
    "getrandom",
    "rand",
    "ulid",
    "notify",
    "walkdir",
    "tempfile",
];

/// Every crate `papote-core` depends on, directly or not, read from `Cargo.lock`. The lock
/// also lists dev-dependencies, so this is stricter than the build: core's tests must not
/// pull IO crates either.
///
/// Packages are told apart by name **and version**: two versions of one crate are two
/// packages (core's `crypto-common` 0.1 is not the 0.2 another crate uses with `getrandom`).
/// A dependency is written `name` when the lock holds one version of it, else
/// `name version` (and a source when needed).
fn core_closure() -> BTreeSet<String> {
    let text = std::fs::read_to_string(root().join("Cargo.lock")).expect("Cargo.lock");
    let lock: toml::Table = toml::from_str(&text).expect("Cargo.lock is TOML");
    let packages = lock["package"].as_array().expect("packages");
    let mut versions: HashMap<String, Vec<String>> = HashMap::new();
    for pkg in packages {
        let name = pkg["name"].as_str().expect("name").to_owned();
        let version = pkg["version"].as_str().expect("version").to_owned();
        versions.entry(name).or_default().push(version);
    }
    // "name" or "name version [(source)]" to (name, version).
    let package_of = |dep: &str| -> Option<(String, String)> {
        let mut parts = dep.split(' ');
        let name = parts.next()?.to_owned();
        let version = match parts.next() {
            Some(v) => v.to_owned(),
            None => versions.get(&name)?.first()?.clone(),
        };
        Some((name, version))
    };
    let mut deps: HashMap<(String, String), Vec<(String, String)>> = HashMap::new();
    for pkg in packages {
        let id = (
            pkg["name"].as_str().expect("name").to_owned(),
            pkg["version"].as_str().expect("version").to_owned(),
        );
        let list: Vec<(String, String)> = pkg
            .get("dependencies")
            .and_then(|d| d.as_array())
            .map(|d| {
                d.iter()
                    .filter_map(|v| v.as_str())
                    .filter_map(package_of)
                    .collect()
            })
            .unwrap_or_default();
        deps.entry(id).or_default().extend(list);
    }
    let mut seen = BTreeSet::new();
    let mut todo: Vec<(String, String)> = package_of("papote-core").into_iter().collect();
    while let Some(id) = todo.pop() {
        if seen.insert(id.clone()) {
            todo.extend(deps.get(&id).cloned().unwrap_or_default());
        }
    }
    seen.into_iter().map(|(name, _)| name).collect()
}

#[test]
fn papote_core_depends_on_no_io_crate() {
    let closure = core_closure();
    assert!(closure.contains("serde"), "the lock was read: {closure:?}");
    let found: Vec<&str> = IO_CRATES
        .iter()
        .copied()
        .filter(|c| closure.contains(*c))
        .collect();
    assert!(found.is_empty(), "papote-core reaches IO crates: {found:?}");
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn workspace_sources() -> Vec<PathBuf> {
    let mut files = Vec::new();
    rust_files(&root().join("crates"), &mut files);
    assert!(files.len() > 10, "sources found: {}", files.len());
    files
}

#[test]
fn no_file_exceeds_500_lines() {
    let long: Vec<String> = workspace_sources()
        .into_iter()
        .filter_map(|f| {
            let lines = std::fs::read_to_string(&f).ok()?.lines().count();
            (lines > 500).then(|| format!("{} ({lines} lines)", f.display()))
        })
        .collect();
    assert!(long.is_empty(), "split these files: {long:?}");
}

#[test]
fn processes_are_spawned_only_by_papote_process() {
    // Built from parts so this file does not match itself.
    let patterns = [
        ["process", "::Command"].concat(),
        ["Command", "::new"].concat(),
    ];
    let offenders: Vec<String> = workspace_sources()
        .into_iter()
        .filter(|f| {
            let s = f.to_string_lossy().replace('\\', "/");
            !s.contains("/crates/papote-process/")
        })
        .filter(|f| {
            let text = std::fs::read_to_string(f).unwrap_or_default();
            patterns.iter().any(|p| text.contains(p.as_str()))
        })
        .map(|f| f.display().to_string())
        .collect();
    assert!(
        offenders.is_empty(),
        "spawn through papote-process instead: {offenders:?}"
    );
}

/// The test files of `tests/` that neither `tests/main.rs` declares nor a `[[test]]` target of
/// `manifest` builds, in a crate whose integration tests are one binary (`autotests = false`):
/// cargo builds only the listed targets there, so an undeclared file's tests would silently
/// never run.
fn undeclared_test_files(krate: &Path, manifest: &toml::Table) -> Vec<String> {
    let name = krate.file_name().unwrap_or_default().to_string_lossy();
    let main = std::fs::read_to_string(krate.join("tests/main.rs")).unwrap_or_default();
    let targets = manifest.get("test").and_then(|t| t.as_array());
    let declared: BTreeSet<&str> = main
        .lines()
        .filter_map(|l| l.trim().strip_prefix("mod ")?.strip_suffix(';'))
        .chain(targets.into_iter().flatten().filter_map(|t| {
            t.get("path")?
                .as_str()?
                .strip_prefix("tests/")?
                .strip_suffix(".rs")
        }))
        .collect();
    let Ok(entries) = std::fs::read_dir(krate.join("tests")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".rs")
                .map(str::to_owned)
        })
        .filter(|stem| stem != "main" && !declared.contains(stem.as_str()))
        .map(|stem| format!("crates/{name}/tests/{stem}.rs"))
        .collect()
}

#[test]
fn every_test_file_is_in_its_crates_test_binary() {
    let mut one_binary = 0;
    let mut undeclared = Vec::new();
    for entry in std::fs::read_dir(root().join("crates"))
        .expect("crates/")
        .flatten()
    {
        let Ok(text) = std::fs::read_to_string(entry.path().join("Cargo.toml")) else {
            continue;
        };
        let manifest: toml::Table = toml::from_str(&text).expect("Cargo.toml is TOML");
        let autotests = manifest["package"]
            .get("autotests")
            .and_then(|v| v.as_bool());
        if autotests == Some(false) {
            one_binary += 1;
            undeclared.extend(undeclared_test_files(&entry.path(), &manifest));
        }
    }
    assert!(one_binary > 0, "no crate with one test binary was found");
    assert!(
        undeclared.is_empty(),
        "declare each as `mod <file>;` in its crate's tests/main.rs, or as a [[test]] of its own: {undeclared:?}"
    );
}

/// What of `std` does IO: files, processes, sockets and name lookups. `std::net`'s address
/// types are plain data and stay allowed.
const STD_IO: &[&str] = &[
    "std::fs",
    "std::process",
    "TcpStream",
    "TcpListener",
    "UdpSocket",
    "ToSocketAddrs",
    "to_socket_addrs",
];

/// The IO `text` reaches through `std`: a path of [`STD_IO`], or `fs` or `process` imported
/// in a group (`use std::{fs, io};`).
fn std_io_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = STD_IO
        .iter()
        .filter(|p| text.contains(*p))
        .map(|p| (*p).to_owned())
        .collect();
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    for group in compact.split("usestd::{").skip(1) {
        let group = group.split(';').next().unwrap_or_default();
        let names = group.split([',', '{', '}']);
        for name in names {
            let module = name.split("::").next().unwrap_or_default();
            if matches!(module, "fs" | "process") {
                found.push(format!("std::{module} (in a use group)"));
            }
        }
    }
    found
}

#[test]
fn papote_core_uses_no_io_of_std() {
    let mut files = Vec::new();
    rust_files(&root().join("crates/papote-core"), &mut files);
    assert!(files.len() > 10, "core sources found: {}", files.len());
    let offenders: Vec<String> = files
        .iter()
        .filter_map(|f| {
            let found = std_io_in(&std::fs::read_to_string(f).ok()?);
            (!found.is_empty()).then(|| format!("{} ({})", f.display(), found.join(", ")))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "papote-core has no IO; take it through a port: {offenders:?}"
    );
}

#[test]
fn the_std_io_check_sees_paths_and_use_groups() {
    assert!(std_io_in("use std::net::{IpAddr, Ipv4Addr};").is_empty());
    assert!(std_io_in("let x = std::fs::read(p);").contains(&"std::fs".to_owned()));
    assert_eq!(
        std_io_in("use std::{\n    collections::HashMap,\n    process::exit,\n};"),
        ["std::process (in a use group)"]
    );
    assert!(!std_io_in("use std::net::TcpStream;").is_empty());
}
