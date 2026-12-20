//! What the guards read: the repository's sources, `Cargo.lock`'s dependency graph, and the
//! patterns they look for. Each finder is a pure function of the text, tested on fixtures.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The repository: from `CARGO_MANIFEST_DIR` as cargo sets it when the test runs, so a test
/// binary built in a shared `target/` checks the checkout that runs it, not the one that built
/// it. The path baked in at build time is the fallback for a binary run by hand.
pub fn root() -> PathBuf {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    manifest.join("../..")
}

/// Every package `start` depends on, directly or not, in the lock file `lock_text`. The lock
/// also lists dev-dependencies, so this is stricter than the build.
///
/// Packages are told apart by name **and version**: two versions of one crate are two
/// packages (core's `crypto-common` 0.1 is not the 0.2 another crate uses with `getrandom`).
/// A dependency is written `name` when the lock holds one version of it, else
/// `name version` (and a source when needed).
pub fn closure_of(lock_text: &str, start: &str) -> BTreeSet<String> {
    let lock: toml::Table = toml::from_str(lock_text).expect("Cargo.lock is TOML");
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
    let mut todo: Vec<(String, String)> = package_of(start).into_iter().collect();
    while let Some(id) = todo.pop() {
        if seen.insert(id.clone()) {
            todo.extend(deps.get(&id).cloned().unwrap_or_default());
        }
    }
    seen.into_iter().map(|(name, _)| name).collect()
}

/// The names of the dependencies `manifest` declares itself, in every table (normal, dev,
/// build, and each `[target.'cfg(…)']`).
pub fn direct_dependencies(manifest: &toml::Table) -> BTreeSet<String> {
    const TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];
    let mut tables: Vec<&toml::Table> = TABLES
        .iter()
        .filter_map(|t| manifest.get(*t)?.as_table())
        .collect();
    if let Some(targets) = manifest.get("target").and_then(|t| t.as_table()) {
        for target in targets.values().filter_map(|t| t.as_table()) {
            tables.extend(TABLES.iter().filter_map(|t| target.get(*t)?.as_table()));
        }
    }
    tables.into_iter().flat_map(|t| t.keys().cloned()).collect()
}

/// The `.rs` files under `dir`, `target` folders left out.
pub fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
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

/// The Rust sources the backend rules hold: every crate's, and every plugin's backend
/// (`plugins/*/backend`).
pub fn workspace_sources() -> Vec<PathBuf> {
    let mut files = Vec::new();
    rust_files(&root().join("crates"), &mut files);
    let crates = files.len();
    assert!(crates > 10, "crate sources found: {crates}");
    if let Ok(plugins) = std::fs::read_dir(root().join("plugins")) {
        for plugin in plugins.flatten() {
            rust_files(&plugin.path().join("backend"), &mut files);
        }
    }
    assert!(files.len() > crates, "no plugin backend source was found");
    files
}

/// `path` with `/` separators, from the repository's root.
pub fn shown(path: &Path) -> String {
    let full = path.to_string_lossy().replace('\\', "/");
    let root = root().to_string_lossy().replace('\\', "/");
    full.strip_prefix(&root)
        .map(|p| p.trim_start_matches('/').to_owned())
        .unwrap_or(full)
}

/// Whether `path` (as [`shown`]) is a plugin's test code: in a `tests` folder, or a file
/// named `tests.rs` or `*_tests.rs`. A plugin's code runs as a WebAssembly component, which
/// cannot start a process; its tests run natively and set up fixtures with `git`.
pub fn is_plugin_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    path.starts_with("plugins/")
        && (path.contains("/tests/") || name == "tests.rs" || name.ends_with("_tests.rs"))
}

/// The ways `text` starts a process without `papote-process`: `std`/`tokio`'s `Command`
/// (named whole, so `SlashCommand::new` is not one; imported in a group too), the Win32
/// `CreateProcess*`, `ShellExecute*` and `WinExec`, `posix_spawn`, `fork`/`exec*` of `libc`
/// and `nix`, and `duct`'s `cmd!`. Comment lines are skipped.
pub fn spawns_in(text: &str) -> Vec<String> {
    // Built from parts so this file does not match itself.
    let calls: Vec<String> = [
        ["process", "::Command"].concat(),
        ["Command", "::new"].concat(),
        ["Create", "Process"].concat(),
        ["Shell", "Execute"].concat(),
        ["Win", "Exec("].concat(),
        ["posix", "_spawn"].concat(),
        ["libc::", "fork"].concat(),
        ["libc::", "vfork"].concat(),
        ["libc::", "exec"].concat(),
        ["unistd::", "fork"].concat(),
        ["unistd::", "exec"].concat(),
        ["duct::", "cmd"].concat(),
    ]
    .into();
    let code: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut found: Vec<String> = calls
        .into_iter()
        .filter(|call| has_word(&code, call))
        .collect();
    let compact: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let group_start = ["process", "::{"].concat();
    for (at, _) in compact.match_indices(&group_start) {
        if !word_starts(&compact, at) {
            continue;
        }
        let group = compact[at + group_start.len()..]
            .split(';')
            .next()
            .unwrap_or_default();
        if group
            .split([',', '{', '}'])
            .any(|n| n.starts_with("Command"))
        {
            found.push([group_start.as_str(), "Command}"].concat());
        }
    }
    found
}

/// Whether the word at byte `at` of `text` starts there: no letter, digit or `_` before it.
fn word_starts(text: &str, at: usize) -> bool {
    !text[..at]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// Whether `text` holds `word` not preceded by a letter, digit or `_`.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word)
        .any(|(at, _)| word_starts(text, at))
}

/// The modules `main` (a crate's `tests/main.rs`) declares: `mod x;`, with any visibility
/// and attributes before it on the line.
pub fn declared_mods(main: &str) -> BTreeSet<String> {
    main.lines()
        .filter_map(|line| {
            let mut rest = line.trim();
            while let Some(after) = rest.strip_prefix("#[") {
                rest = after.split_once(']')?.1.trim_start();
            }
            if let Some(after) = rest.strip_prefix("pub") {
                rest = match after.trim_start().strip_prefix('(') {
                    Some(scoped) => scoped.split_once(')')?.1,
                    None => after,
                }
                .trim_start();
            }
            let name = rest.strip_prefix("mod ")?.trim().strip_suffix(';')?;
            Some(name.trim().to_owned())
        })
        .collect()
}

/// The test files of `tests/` that neither `tests/main.rs` declares nor a `[[test]]` target of
/// `manifest` builds, in a crate whose integration tests are one binary (`autotests = false`):
/// cargo builds only the listed targets there, so an undeclared file's tests would silently
/// never run.
pub fn undeclared_test_files(krate: &Path, manifest: &toml::Table) -> Vec<String> {
    let name = krate.file_name().unwrap_or_default().to_string_lossy();
    let main = std::fs::read_to_string(krate.join("tests/main.rs")).unwrap_or_default();
    let targets = manifest.get("test").and_then(|t| t.as_array());
    let mut declared = declared_mods(&main);
    declared.extend(targets.into_iter().flatten().filter_map(|t| {
        let path = t.get("path")?.as_str()?;
        Some(path.strip_prefix("tests/")?.strip_suffix(".rs")?.to_owned())
    }));
    let Ok(entries) = std::fs::read_dir(krate.join("tests")) else {
        return Vec::new();
    };
    let mut undeclared: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".rs")
                .map(str::to_owned)
        })
        .filter(|stem| stem != "main" && !declared.contains(stem))
        .map(|stem| format!("crates/{name}/tests/{stem}.rs"))
        .collect();
    undeclared.sort();
    undeclared
}

/// The line that makes the checkout an input of a crate's build (`PAPOTE_CHECKOUT` of
/// .cargo/config.toml, which says why).
pub const CHECKOUT_LINE: &str = "const _: Option<&str> = option_env!(\"PAPOTE_CHECKOUT\");";

/// Whether `text` holds [`CHECKOUT_LINE`] at the top level: a line of its own, not indented
/// (so neither in a comment nor in a module a `cfg` may leave out).
pub fn reads_checkout(text: &str) -> bool {
    text.lines().any(|line| line.trim_end() == CHECKOUT_LINE)
}

/// The folders of the crates a checkout builds into the target folders its worktrees share:
/// `crates/*` (the workspace) and, two levels under `plugins/`, each folder with a `Cargo.toml`
/// (`<plugin>/backend`, `<plugin>/e2e`, `shared/<crate>`), whatever workspace it belongs to.
pub fn local_crates(root: &Path) -> Vec<PathBuf> {
    let folders = |dir: PathBuf| -> Vec<PathBuf> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let paths = entries.map(|e| e.path());
        paths
            .filter(|p| p.is_dir() && !p.ends_with("node_modules"))
            .collect()
    };
    let mut crates = folders(root.join("crates"));
    crates.extend(folders(root.join("plugins")).into_iter().flat_map(&folders));
    crates.retain(|c| c.join("Cargo.toml").is_file());
    crates.sort();
    crates
}

/// The files of the crate in `krate` that must read the checkout: its library's root when it
/// has one (its programs and tests depend on the library, so they are rebuilt with it), else
/// each program's root, else (a crate of tests alone, as the plugins' `e2e`) each `tests/*.rs`;
/// and its build script, which cargo compiles and runs apart.
pub fn crate_roots(krate: &Path, manifest: &toml::Table) -> Vec<PathBuf> {
    let path_of = |target: &toml::Value| Some(krate.join(target.get("path")?.as_str()?));
    let lib = manifest
        .get("lib")
        .and_then(path_of)
        .unwrap_or_else(|| krate.join("src/lib.rs"));
    let mut roots = if lib.is_file() {
        vec![lib]
    } else {
        let bins = manifest.get("bin").and_then(|b| b.as_array());
        let bins: Vec<PathBuf> = bins.into_iter().flatten().filter_map(path_of).collect();
        let main = krate.join("src/main.rs");
        if !bins.is_empty() {
            bins
        } else if main.is_file() {
            vec![main]
        } else {
            let tests = std::fs::read_dir(krate.join("tests"));
            let mut tests: Vec<PathBuf> = tests
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "rs"))
                .collect();
            tests.sort();
            // No root at all: the missing main.rs is answered, so the crate is reported.
            if tests.is_empty() { vec![main] } else { tests }
        }
    };
    let package = manifest.get("package");
    let build = package.and_then(|p| p.get("build")?.as_str());
    let build = krate.join(build.unwrap_or("build.rs"));
    if build.is_file() {
        roots.push(build);
    }
    roots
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
pub fn std_io_in(text: &str) -> Vec<String> {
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
