//! The rules of the backend design that a compiler does not check.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "guards/orphans.rs"]
mod orphans;
#[path = "guards/plugin_names.rs"]
mod plugin_names;
#[path = "guards/plugin_names_known.rs"]
mod plugin_names_known;
#[path = "guards/plugin_names_md.rs"]
mod plugin_names_md;
#[path = "guards/plugin_names_md_known.rs"]
mod plugin_names_md_known;
#[path = "guards/plugin_names_md_scan.rs"]
mod plugin_names_md_scan;
#[path = "guards/plugin_names_scan.rs"]
mod plugin_names_scan;
#[path = "guards/support.rs"]
mod support;

use std::collections::BTreeSet;
use support::{
    CHECKOUT_LINE, closure_of, crate_roots, declared_mods, direct_dependencies, is_plugin_test,
    local_crates, reads_checkout, root, rust_files, shown, spawns_in, std_io_in,
    undeclared_test_files, workspace_sources,
};

/// Crates that do IO (network, files, SQLite, processes, OS randomness, async runtimes, the
/// OS's own interfaces).
const IO_CRATES: &[&str] = &[
    "tokio",
    "mio",
    "socket2",
    "async-std",
    "smol",
    "async-io",
    "polling",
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
    "ignore",
    "tempfile",
    "fs-err",
    "memmap2",
    "dirs",
    "nix",
    "windows",
];

/// OS crates `papote-core` may not name itself, though they are in its closure: `libc` comes
/// through `sha2`'s `cpufeatures` (reading the CPU's features, no IO), and `windows-sys`
/// reaches it only through `ts-rs`'s proc-macro (`termcolor`), which runs at build time.
const NOT_DIRECT: &[&str] = &["libc", "windows-sys", "winapi"];

/// Files over the 500-line cap that were there when the plugins' backends were first checked
/// (2026-12-08), left for their owners to split. A file that drops under the cap leaves the
/// list; a new one never joins it.
const KNOWN_LONG: &[&str] = &[
    "plugins/security/backend/src/tests.rs",
    "plugins/security/backend/src/tests/docker.rs",
    "plugins/wiki/backend/src/tests/store_tests.rs",
];

#[test]
fn papote_core_depends_on_no_io_crate() {
    let lock = std::fs::read_to_string(root().join("Cargo.lock")).expect("Cargo.lock");
    let closure = closure_of(&lock, "papote-core");
    assert!(closure.contains("serde"), "the lock was read: {closure:?}");
    let found: Vec<&str> = IO_CRATES
        .iter()
        .copied()
        .filter(|c| closure.contains(*c))
        .collect();
    assert!(found.is_empty(), "papote-core reaches IO crates: {found:?}");
}

#[test]
fn papote_core_names_no_os_crate_itself() {
    let text = std::fs::read_to_string(root().join("crates/papote-core/Cargo.toml"))
        .expect("core's manifest");
    let manifest: toml::Table = toml::from_str(&text).expect("TOML");
    let direct = direct_dependencies(&manifest);
    assert!(
        direct.contains("serde"),
        "the manifest was read: {direct:?}"
    );
    let found: Vec<&&str> = IO_CRATES
        .iter()
        .chain(NOT_DIRECT)
        .filter(|c| direct.contains(**c))
        .collect();
    assert!(
        found.is_empty(),
        "papote-core depends on OS crates: {found:?}"
    );
}

#[test]
fn the_closure_follows_versions_and_the_direct_list_every_table() {
    let lock = r#"
[[package]]
name = "core"
version = "1.0.0"
dependencies = ["a", "b 2.0.0"]
[[package]]
name = "a"
version = "1.0.0"
[[package]]
name = "b"
version = "1.0.0"
dependencies = ["libc"]
[[package]]
name = "b"
version = "2.0.0"
[[package]]
name = "libc"
version = "0.2.0"
"#;
    let closure = closure_of(lock, "core");
    assert_eq!(
        closure,
        BTreeSet::from(["core", "a", "b"].map(str::to_owned))
    );
    let manifest: toml::Table = toml::from_str(
        "[dependencies]\nserde = \"1\"\n[dev-dependencies]\ntempfile = \"3\"\n\
         [target.'cfg(windows)'.dependencies]\nwindows-sys = \"0.61\"\n",
    )
    .expect("TOML");
    assert_eq!(
        direct_dependencies(&manifest),
        BTreeSet::from(["serde", "tempfile", "windows-sys"].map(str::to_owned))
    );
}

#[test]
fn no_file_exceeds_500_lines() {
    let mut long = Vec::new();
    let mut known_now = BTreeSet::new();
    for file in workspace_sources() {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let lines = text.lines().count();
        let path = shown(&file);
        if lines <= 500 {
            continue;
        }
        if KNOWN_LONG.contains(&path.as_str()) {
            known_now.insert(path);
        } else {
            long.push(format!("{path} ({lines} lines)"));
        }
    }
    assert!(long.is_empty(), "split these files: {long:?}");
    let split: Vec<&&str> = KNOWN_LONG
        .iter()
        .filter(|k| !known_now.contains(**k))
        .collect();
    assert!(
        split.is_empty(),
        "now under 500 lines (or gone): take them out of KNOWN_LONG: {split:?}"
    );
}

#[test]
fn processes_are_spawned_only_by_papote_process() {
    let offenders: Vec<String> = workspace_sources()
        .into_iter()
        .filter_map(|file| {
            let path = shown(&file);
            if path.starts_with("crates/papote-process/") || is_plugin_test(&path) {
                return None;
            }
            let found = spawns_in(&std::fs::read_to_string(&file).ok()?);
            (!found.is_empty()).then(|| format!("{path} ({})", found.join(", ")))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "spawn through papote-process instead: {offenders:?}"
    );
}

#[test]
fn the_spawn_check_sees_whole_names_win32_libc_and_groups_but_not_comments() {
    // Built from parts so this file does not match itself.
    let spawn = |parts: &[&str]| spawns_in(&parts.concat());
    assert!(!spawn(&["let c = std::process::Comm", "and::new(\"git\");"]).is_empty());
    assert!(!spawn(&["use std::process::{Stdio, ", "Command as C};"]).is_empty());
    assert!(!spawn(&["unsafe { Create", "ProcessW(null(), cmd, …) }"]).is_empty());
    assert!(!spawn(&["Shell", "ExecuteW(0, op, file, …)"]).is_empty());
    assert!(!spawn(&["libc::", "fork()"]).is_empty());
    assert!(!spawn(&["nix::unistd::", "execvp(&p, &a)"]).is_empty());
    assert!(!spawn(&["posix", "_spawn(&mut pid, …)"]).is_empty());
    assert!(!spawn(&["duct::", "cmd!(\"ls\")"]).is_empty());
    assert!(spawn(&["let c = SlashComm", "and::new(\"x\");"]).is_empty());
    assert!(spawn(&["use papote_process::{", "Command};"]).is_empty());
    assert!(spawn(&["/// starts with Create", "ProcessW itself"]).is_empty());
    assert!(is_plugin_test("plugins/git/backend/src/tests/mod.rs"));
    assert!(is_plugin_test("plugins/files/backend/src/walk_tests.rs"));
    assert!(!is_plugin_test("plugins/git/backend/src/repo.rs"));
    assert!(!is_plugin_test("crates/papote-server/tests/main.rs"));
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

#[test]
fn a_module_is_declared_whatever_its_visibility_and_attributes() {
    let main = "mod common;\npub mod a;\npub(crate) mod b;\n#[cfg(windows)] mod c;\n\
                #[cfg(test)] #[allow(dead_code)] pub mod d;\n// mod e;\nmod f { }\n";
    assert_eq!(
        declared_mods(main),
        BTreeSet::from(["common", "a", "b", "c", "d"].map(str::to_owned))
    );
    let krate = tempfile::tempdir().expect("a folder");
    let tests = krate.path().join("tests");
    std::fs::create_dir(&tests).expect("tests/");
    for file in ["main.rs", "a.rs", "own.rs", "lost.rs"] {
        std::fs::write(tests.join(file), "").expect("a file");
    }
    std::fs::write(tests.join("main.rs"), "pub mod a;\n").expect("main.rs");
    let manifest: toml::Table =
        toml::from_str("[[test]]\nname = \"own\"\npath = \"tests/own.rs\"\n").expect("TOML");
    let name = krate.path().file_name().expect("a name").to_string_lossy();
    assert_eq!(
        undeclared_test_files(krate.path(), &manifest),
        [format!("crates/{name}/tests/lost.rs")]
    );
}

/// Worktrees share one target folder, where cargo names a local crate alike in every checkout:
/// only a tracked input that differs keeps one from reusing another's build. The plugins' crates
/// build into a shared folder of their own (plugins/.cargo/config.toml) and are checked too:
/// cargo reads the root's config, so its `[env]`, from their folders as well.
#[test]
fn every_workspace_crate_reads_the_checkout_that_builds_it() {
    let config =
        std::fs::read_to_string(root().join(".cargo/config.toml")).expect("cargo's config");
    let config: toml::Table = toml::from_str(&config).expect("TOML");
    let var = config.get("env").and_then(|e| e.get("PAPOTE_CHECKOUT"));
    assert_eq!(
        var.and_then(|v| v.get("relative")?.as_bool()),
        Some(true),
        ".cargo/config.toml sets PAPOTE_CHECKOUT to its checkout: {var:?}"
    );
    let crates = local_crates(&root());
    let of_plugins = crates
        .iter()
        .filter(|c| c.starts_with(root().join("plugins")));
    let of_plugins = of_plugins.count();
    assert!(
        crates.len() - of_plugins > 10 && of_plugins > 10,
        "crates found: {}, {of_plugins} of them under plugins/",
        crates.len()
    );
    let mut missing = Vec::new();
    for krate in crates {
        let text = std::fs::read_to_string(krate.join("Cargo.toml")).expect("Cargo.toml");
        let manifest: toml::Table = toml::from_str(&text).expect("Cargo.toml is TOML");
        for file in crate_roots(&krate, &manifest) {
            // A root that cannot be read is reported too: it was not checked.
            if !reads_checkout(&std::fs::read_to_string(&file).unwrap_or_default()) {
                missing.push(shown(&file));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "add `{CHECKOUT_LINE}` at the top level (.cargo/config.toml says why) of: {missing:?}"
    );
}

#[test]
fn the_checkout_line_counts_at_the_top_level_and_roots_follow_the_manifest() {
    assert!(reads_checkout(&format!(
        "//! Docs.\r\n\r\n{CHECKOUT_LINE}\r\nmod a;\r\n"
    )));
    assert!(!reads_checkout(&format!("// {CHECKOUT_LINE}\n")));
    assert!(!reads_checkout(&format!(
        "mod a {{\n    {CHECKOUT_LINE}\n}}\n"
    )));
    assert!(!reads_checkout("mod a;\n"));
    let krate = tempfile::tempdir().expect("a folder");
    let at = |file: &str| krate.path().join(file);
    std::fs::create_dir(at("src")).expect("src/");
    for file in ["src/main.rs", "src/tool.rs", "build.rs"] {
        std::fs::write(at(file), "").expect("a file");
    }
    let plain: toml::Table = toml::from_str("[package]\nname = \"x\"\n").expect("TOML");
    let named: toml::Table = toml::from_str(
        "[package]\nname = \"x\"\n[[bin]]\nname = \"tool\"\npath = \"src/tool.rs\"\n",
    )
    .expect("TOML");
    assert_eq!(
        crate_roots(krate.path(), &plain),
        [at("src/main.rs"), at("build.rs")]
    );
    assert_eq!(
        crate_roots(krate.path(), &named),
        [at("src/tool.rs"), at("build.rs")]
    );
    std::fs::write(at("src/lib.rs"), "").expect("a file");
    assert_eq!(
        crate_roots(krate.path(), &named),
        [at("src/lib.rs"), at("build.rs")]
    );
}

#[test]
fn a_crate_of_tests_alone_is_read_at_each_test_and_local_crates_are_found_by_their_manifest() {
    let repo = tempfile::tempdir().expect("a folder");
    let at = |file: &str| repo.path().join(file);
    for (folder, manifest) in [
        ("crates/a/src", "crates/a/Cargo.toml"),
        ("crates/a/nested/src", "crates/a/nested/Cargo.toml"),
        ("plugins/p/backend/src", "plugins/p/backend/Cargo.toml"),
        ("plugins/p/e2e/tests/data", "plugins/p/e2e/Cargo.toml"),
        ("plugins/shared/s/src", "plugins/shared/s/Cargo.toml"),
        ("plugins/p/views", "plugins/Cargo.toml"),
        (
            "plugins/node_modules/n",
            "plugins/node_modules/n/Cargo.toml",
        ),
    ] {
        std::fs::create_dir_all(at(folder)).expect("a folder");
        std::fs::write(at(manifest), "[package]\nname = \"x\"\n").expect("a manifest");
    }
    assert_eq!(
        local_crates(repo.path()),
        [
            "crates/a",
            "plugins/p/backend",
            "plugins/p/e2e",
            "plugins/shared/s"
        ]
        .map(at)
    );
    let plain: toml::Table = toml::from_str("[package]\nname = \"x\"\n").expect("TOML");
    let e2e = at("plugins/p/e2e");
    // Neither a library, a program nor a test: the root it lacks is answered, so it is reported.
    assert_eq!(crate_roots(&e2e, &plain), [e2e.join("src/main.rs")]);
    for file in [
        "tests/b.rs",
        "tests/a.rs",
        "tests/notes.md",
        "tests/data/c.rs",
    ] {
        std::fs::write(e2e.join(file), "").expect("a file");
    }
    assert_eq!(
        crate_roots(&e2e, &plain),
        [e2e.join("tests/a.rs"), e2e.join("tests/b.rs")]
    );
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
