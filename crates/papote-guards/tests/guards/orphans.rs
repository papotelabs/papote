//! Rust files no crate includes: cargo skips a `.rs` file that no `mod` line (or `Cargo.toml`
//! target) leads to, without a word, so its tests never run. This follows cargo's targets and the
//! compiler's module paths from the text alone; a module a macro declares is not seen.

use super::support::root;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// Files by their path from the repository's root, with their text.
type Files = BTreeMap<PathBuf, String>;

/// A `mod name;`.
#[derive(Debug, PartialEq)]
struct ModLine {
    name: String,
    /// The files its `#[path]`s name (several under `cfg_attr`).
    paths: Vec<String>,
    /// The inline modules around it, outermost first.
    inside: Vec<String>,
}

/// What a source file leads to.
#[derive(Debug, Default)]
struct Links {
    mods: Vec<ModLine>,
    /// Its `include!("file.rs")`s.
    includes: Vec<String>,
}

/// The tokens of Rust `text`: names (a raw one without its `r#`), single characters, and strings
/// as `"` and their content. Comments, raw strings, characters and blanks are left out.
fn tokens(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let is_name = |ch: char| ch.is_alphanumeric() || ch == '_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        match (at(i), at(i + 1)) {
            ('/', '/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            ('/', '*') => {
                let mut depth = 0;
                while i < c.len() {
                    match (at(i), at(i + 1)) {
                        ('/', '*') => depth += 1,
                        ('*', '/') => depth -= 1,
                        _ => {
                            i += 1;
                            continue;
                        }
                    }
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                }
            }
            ('"', _) => {
                let start = i;
                i += 1;
                while i < c.len() && c[i] != '"' {
                    i += if c[i] == '\\' { 2 } else { 1 };
                }
                out.push(c[start..i.min(c.len())].iter().collect());
                i += 1;
            }
            ('\'', '\\') => {
                i += 3;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
            }
            // A character, else a lifetime's quote.
            ('\'', _) => i += if at(i + 2) == '\'' { 3 } else { 1 },
            (ch, _) if is_name(ch) => {
                let start = i;
                while is_name(at(i)) {
                    i += 1;
                }
                let name: String = c[start..i].iter().collect();
                let hashes = c[i..].iter().take_while(|h| **h == '#').count();
                if matches!(name.as_str(), "r" | "br" | "cr") && at(i + hashes) == '"' {
                    i += hashes + 1;
                    let ends = |i: usize| at(i) == '"' && (1..=hashes).all(|h| at(i + h) == '#');
                    while i < c.len() && !ends(i) {
                        i += 1;
                    }
                    i += hashes + 1;
                } else if name == "r" && hashes == 1 {
                    i += 1;
                } else {
                    out.push(name);
                }
            }
            (ch, _) => {
                if !ch.is_whitespace() {
                    out.push(ch.to_string());
                }
                i += 1;
            }
        }
    }
    out
}

/// The files `text` leads to.
fn links_of(text: &str) -> Links {
    let t = tokens(text);
    let is = |i: usize, s: &str| t.get(i).is_some_and(|x| x == s);
    let string = |i: usize| Some(t.get(i)?.strip_prefix('"')?.to_owned());
    let mut links = Links::default();
    // The open braces: an inline module's name, or None for any other block.
    let mut open: Vec<Option<String>> = Vec::new();
    let mut paths: Vec<String> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if is(i, "#") && is(i + 1, "[") {
            let mut depth = 0;
            while i < t.len() {
                if is(i, "[") {
                    depth += 1;
                } else if is(i, "]") {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                } else if is(i, "path") && is(i + 1, "=") {
                    paths.extend(string(i + 2));
                }
                i += 1;
            }
        } else if is(i, "mod") && is(i + 2, ";") {
            links.mods.push(ModLine {
                name: t[i + 1].clone(),
                paths: std::mem::take(&mut paths),
                inside: open.iter().flatten().cloned().collect(),
            });
            i += 2;
        } else if is(i, "mod") && is(i + 2, "{") {
            let name = std::mem::take(&mut paths).into_iter().next();
            open.push(Some(name.unwrap_or_else(|| t[i + 1].clone())));
            i += 2;
        } else if is(i, "include") && is(i + 1, "!") {
            links.includes.extend(string(i + 3));
        } else if is(i, "{") {
            open.push(None);
        } else if is(i, "}") {
            open.pop();
        } else if is(i, ";") {
            paths.clear();
        }
        i += 1;
    }
    links
}

/// `path` with its `.` and `..` resolved by name.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The roots of the targets of the crate in `krate`, those among `own` (its `.rs` files): the ones
/// `manifest` names and the ones cargo finds itself. None without a `[package]` (a workspace).
fn target_roots(krate: &Path, manifest: &toml::Table, own: &[PathBuf]) -> Vec<PathBuf> {
    const KINDS: [(&str, &str, &str); 4] = [
        ("bin", "src/bin", "autobins"),
        ("test", "tests", "autotests"),
        ("bench", "benches", "autobenches"),
        ("example", "examples", "autoexamples"),
    ];
    let Some(package) = manifest.get("package") else {
        return Vec::new();
    };
    let path_of = |target: &toml::Value| Some(krate.join(target.get("path")?.as_str()?));
    let auto = |key: &str| package.get(key).and_then(|v| v.as_bool()) != Some(false);
    let build = package.get("build").and_then(|b| b.as_str());
    let lib = manifest.get("lib").and_then(path_of);
    let mut wanted = BTreeSet::from([
        krate.join(build.unwrap_or("build.rs")),
        lib.unwrap_or_else(|| krate.join("src/lib.rs")),
    ]);
    if auto("autobins") {
        wanted.insert(krate.join("src/main.rs"));
    }
    for (kind, folder, key) in KINDS {
        let folder = krate.join(folder);
        let targets = manifest.get(kind).and_then(|t| t.as_array());
        for target in targets.into_iter().flatten() {
            if let Some(path) = path_of(target) {
                wanted.insert(path);
            } else if let Some(name) = target.get("name").and_then(|n| n.as_str()) {
                wanted.insert(folder.join(format!("{name}.rs")));
                wanted.insert(folder.join(name).join("main.rs"));
                if kind == "bin" {
                    wanted.insert(krate.join("src/main.rs"));
                }
            }
        }
        if auto(key) {
            // `<folder>/x.rs` and `<folder>/x/main.rs`.
            let found = own.iter().filter(|f| {
                let dir = f.parent();
                dir == Some(&folder)
                    || f.ends_with("main.rs") && dir.and_then(Path::parent) == Some(&folder)
            });
            wanted.extend(found.cloned());
        }
    }
    let wanted: BTreeSet<PathBuf> = wanted.iter().map(|w| normal(w)).collect();
    own.iter()
        .filter(|f| wanted.contains(*f))
        .cloned()
        .collect()
}

/// The `.rs` files of `files` that lie in a crate's folder and that no crate's target leads to.
fn orphans(files: &Files) -> Vec<String> {
    let mut crates: BTreeMap<&Path, Vec<PathBuf>> = files
        .keys()
        .filter(|f| f.ends_with("Cargo.toml"))
        .filter_map(|f| Some((f.parent()?, Vec::new())))
        .collect();
    for file in files.keys().filter(|f| !f.ends_with("Cargo.toml")) {
        let owner = file.ancestors().skip(1).find(|d| crates.contains_key(d));
        if let Some(own) = owner.and_then(|d| crates.get_mut(d)) {
            own.push(file.clone());
        }
    }
    // Each file to follow, with the folder its `mod x;` lines look in.
    let mut todo: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (krate, own) in &crates {
        let manifest: toml::Table =
            toml::from_str(&files[&krate.join("Cargo.toml")]).expect("Cargo.toml is TOML");
        for file in target_roots(krate, &manifest, own) {
            let dir = file.parent().unwrap_or(krate).to_owned();
            todo.push((file, dir));
        }
    }
    let mut seen = BTreeSet::new();
    while let Some((file, base)) = todo.pop() {
        let Some(text) = files.get(&file) else {
            continue;
        };
        if !seen.insert((file.clone(), base.clone())) {
            continue;
        }
        let dir = file.parent().unwrap_or(Path::new("")).to_owned();
        let links = links_of(text);
        for include in links.includes {
            todo.push((normal(&dir.join(include)), base.clone()));
        }
        for line in links.mods {
            let near = line.inside.iter().fold(base.clone(), |b, m| b.join(m));
            for path in &line.paths {
                let from = if line.inside.is_empty() { &dir } else { &near };
                let target = normal(&from.join(path));
                let beside = target.parent().unwrap_or(&dir).to_owned();
                todo.push((target, beside));
            }
            let own = near.join(&line.name);
            todo.push((near.join(format!("{}.rs", line.name)), own.clone()));
            todo.push((own.join("mod.rs"), own));
        }
    }
    let reached: BTreeSet<&PathBuf> = seen.iter().map(|(file, _)| file).collect();
    let mut lost: Vec<String> = crates
        .values()
        .flatten()
        .filter(|f| !reached.contains(f))
        .map(|f| f.to_string_lossy().replace('\\', "/"))
        .collect();
    lost.sort();
    lost
}

/// Reads the `.rs` files and `Cargo.toml`s under `dir` into `files`, by their path from `repo`;
/// what builds and installs write (`target`, `node_modules`, `dist`) is left out.
fn read_into(repo: &Path, dir: &Path, files: &mut Files) {
    for entry in std::fs::read_dir(dir).expect("a source folder").flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if entry.file_type().expect("a file type").is_dir() {
            if !["target", "node_modules", "dist"]
                .iter()
                .any(|n| name == *n)
            {
                read_into(repo, &path, files);
            }
        } else if name == "Cargo.toml" || path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let shown = path.strip_prefix(repo).expect("under the repository");
            files.insert(shown.to_owned(), text);
        }
    }
}

#[test]
fn every_rust_file_is_in_a_crate() {
    let repo = root();
    let mut files = Files::new();
    for folder in ["crates", "plugins"] {
        let before = files.len();
        read_into(&repo, &repo.join(folder), &mut files);
        let found = files.len() - before;
        assert!(found > 100, "Rust files found in {folder}/: {found}");
    }
    let lost = orphans(&files);
    assert!(
        lost.is_empty(),
        "cargo never compiles these files nor runs their tests: add the `mod` line (or the \
         Cargo.toml target) that leads to each, or delete it: {lost:#?}"
    );
}

const PACKAGE: &str = "[package]\nname = \"a\"\n";

/// The orphans of one crate, `c`, by their path in it.
fn lost_in(manifest: &str, sources: &[(&str, &str)]) -> Vec<String> {
    let mut files = Files::from([(PathBuf::from("c/Cargo.toml"), manifest.to_owned())]);
    for (file, text) in sources {
        files.insert(Path::new("c").join(file), (*text).to_owned());
    }
    let lost = orphans(&files).into_iter();
    lost.map(|f| f.trim_start_matches("c/").to_owned())
        .collect()
}

#[test]
fn a_file_no_mod_line_names_is_an_orphan_and_so_is_what_only_it_leads_to() {
    let sources = [
        ("src/lib.rs", "mod used;"),
        ("src/used.rs", ""),
        ("src/lost.rs", "mod below;"),
        ("src/lost/below.rs", ""),
    ];
    assert_eq!(
        lost_in(PACKAGE, &sources),
        ["src/lost.rs", "src/lost/below.rs"]
    );
}

#[test]
fn modules_are_found_as_the_compiler_finds_them() {
    let lib = "pub(crate) mod x;\nmod y;\nmod outer { fn f() {} pub mod inner; }\nmod r#type;\n\
               include!(\"part.rs\");";
    let x = "#[cfg(test)]\n#[path = \"x_tests.rs\"]\nmod tests;\nmod deep;\n\
             #[cfg_attr(windows, path = \"../src/win.rs\")]\nmod os;";
    let sources = [
        ("src/lib.rs", lib),
        ("src/x.rs", x),
        // A file a #[path] names looks for its own modules beside it.
        ("src/x_tests.rs", "mod more;"),
        ("src/more.rs", ""),
        ("src/x/deep.rs", ""),
        ("src/x/os.rs", ""),
        ("src/win.rs", ""),
        ("src/y/mod.rs", "mod z;"),
        ("src/y/z.rs", ""),
        ("src/outer/inner.rs", ""),
        ("src/type.rs", ""),
        ("src/part.rs", ""),
    ];
    assert_eq!(lost_in(PACKAGE, &sources), [""; 0]);
}

#[test]
fn a_mod_line_in_a_comment_or_a_string_counts_for_nothing() {
    let text = "// mod a;\n/* mod b; /* mod c; */ mod d; */\nconst S: &str = \"\\\"mod e;\";\n\
                const R: &str = r#\"mod \"f\"; mod g;\"#;\nconst Q: [char; 2] = ['\"', '\\''];\n\
                fn f<'a>(x: &'a str) {}\nmod real;";
    let names: Vec<String> = links_of(text).mods.into_iter().map(|m| m.name).collect();
    assert_eq!(names, ["real"]);
}

#[test]
fn targets_are_the_ones_cargo_builds() {
    let sources = [
        ("build.rs", ""),
        ("src/main.rs", ""),
        ("src/bin/tool.rs", ""),
        ("benches/b.rs", ""),
        ("examples/e/main.rs", ""),
        ("tests/main.rs", "mod common;"),
        ("tests/common/mod.rs", ""),
        ("tests/named.rs", ""),
        ("tests/other.rs", ""),
    ];
    assert_eq!(lost_in(PACKAGE, &sources), [""; 0]);
    let listed = format!(
        "{PACKAGE}autotests = false\nautobins = false\nautobenches = false\n\
         [[bin]]\nname = \"a\"\npath = \"src/main.rs\"\n\
         [[test]]\nname = \"all\"\npath = \"tests/main.rs\"\n[[test]]\nname = \"named\"\n"
    );
    assert_eq!(
        lost_in(&listed, &sources),
        ["benches/b.rs", "src/bin/tool.rs", "tests/other.rs"]
    );
}

#[test]
fn a_crate_inside_another_is_judged_by_its_own_manifest() {
    let sources = [
        ("src/lib.rs", ""),
        ("lab/Cargo.toml", PACKAGE),
        ("lab/src/lib.rs", ""),
        ("lab/src/lost.rs", ""),
    ];
    assert_eq!(lost_in(PACKAGE, &sources), ["lab/src/lost.rs"]);
}
