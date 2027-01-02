//! Core code names no shipped plugin. A plugin is an add-on: what the core needs from one is a
//! manifest field, a slot or a host capability, never its name. The check reads the string
//! literals of core production code and looks for a shipped plugin's id in them; the cases that
//! exist today are in two tables (`plugin_names_known.rs`): `KNOWN`, which only shrinks, and
//! `OTHER_SENSE`, for a word that is not the plugin there.
//!
//! The scanner is a small lexer, not a parser: a name built at run time (`format!("{id}.status")`,
//! `concat!`) or held in a `const` that another file builds is not seen, and a `#[cfg(test)]`
//! item is skipped by its shape (up to its closing brace or `;`), which a macro-made item can fool.

use super::plugin_names_known::{KNOWN, OTHER_SENSE};
use super::plugin_names_scan::literals;
use super::support::{root, rust_files, shown};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;

/// A table row: the file (from the repository's top, `/`-separated), the plugin ids it names,
/// and why.
pub type Row = (&'static str, &'static [&'static str], &'static str);

/// The ids of the plugins `plugins/` ships (see [`shipped_names`]).
fn shipped_plugins() -> BTreeSet<String> {
    shipped_names().into_keys().collect()
}

/// The plugins `plugins/` ships, each id with its manifest's `name`: each direct subfolder holding
/// a `plugin.json` (`shared/` and `examples/` hold none). Only a manifest that is not there is
/// skipped: one that cannot be read, is not JSON or has no `id` or `name` fails, so no plugin is
/// left out in silence.
pub fn shipped_names() -> BTreeMap<String, String> {
    let mut ids = BTreeMap::new();
    for entry in std::fs::read_dir(root().join("plugins")).expect("plugins/") {
        let manifest = entry
            .expect("an entry of plugins/")
            .path()
            .join("plugin.json");
        let text = match std::fs::read_to_string(&manifest) {
            Ok(text) => text,
            // A folder with no manifest, or a file beside the plugins' folders.
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                continue;
            }
            Err(e) => panic!("{}: {e}", manifest.display()),
        };
        let json: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("{} is not JSON: {e}", manifest.display()));
        let id = json["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{} has no `id`", manifest.display()));
        let name = json["name"]
            .as_str()
            .unwrap_or_else(|| panic!("{} has no `name`", manifest.display()));
        ids.insert(id.to_owned(), name.to_owned());
    }
    ids
}

/// Whether `path` (as [`shown`]) is core production code: a `.rs` file of `crates/` that is not
/// test code, a fixture, vendored, a test plugin or this crate.
fn is_core_production(path: &str) -> bool {
    const SKIPPED_FOLDERS: [&str; 5] = ["tests", "benches", "examples", "fixtures", "vendor"];
    const SKIPPED_PREFIXES: [&str; 3] = [
        "crates/papote-plugin-runner/test-plugin/",
        "crates/papote-plugin-host/lab-plugin/",
        "crates/papote-guards/",
    ];
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    path.starts_with("crates/")
        && !SKIPPED_PREFIXES.iter().any(|p| path.starts_with(p))
        && !parts.iter().any(|p| SKIPPED_FOLDERS.contains(p))
        && name != "tests.rs"
        && !name.ends_with("_tests.rs")
}

/// The id of the plugin `literal` names: exactly an id, or an id then `.` or `__`.
fn names_plugin<'a>(literal: &str, ids: &'a BTreeSet<String>) -> Option<&'a str> {
    ids.iter().map(String::as_str).find(|id| {
        literal
            .strip_prefix(id)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.') || rest.starts_with("__"))
    })
}

/// `(file, id)` to the first literal of that file that names the plugin, for `files` read by `read`.
type Found = BTreeMap<(String, String), String>;

fn names_in(files: &[(String, String)], ids: &BTreeSet<String>) -> Found {
    let mut found = Found::new();
    for (path, text) in files {
        for literal in literals(text) {
            if let Some(id) = names_plugin(&literal, ids) {
                found
                    .entry((path.clone(), id.to_owned()))
                    .or_insert(literal);
            }
        }
    }
    found
}

/// What is wrong with the tables against what the code names, one line each: a malformed table,
/// a case no row covers, a row that no longer applies.
fn problems(found: &Found, other: &[Row], known: &[Row]) -> Vec<String> {
    let mut out = Vec::new();
    let mut listed = BTreeSet::new();
    for (name, table) in [("OTHER_SENSE", other), ("KNOWN", known)] {
        let mut files = BTreeSet::new();
        for (file, ids, why) in table {
            if !files.insert(*file) {
                out.push(format!("{name} lists {file} twice: merge its rows"));
            }
            if ids.is_empty() || why.trim().is_empty() {
                out.push(format!("{name}: the row of {file} needs its ids and a why"));
            }
            for id in *ids {
                if !listed.insert((*file, *id)) {
                    out.push(format!(
                        "{file} lists `{id}` twice, in one row or in both tables: keep it once, \
                         in KNOWN when the code is made for the plugin"
                    ));
                }
            }
        }
    }
    for ((file, id), literal) in found {
        if !listed.contains(&(file.as_str(), id.as_str())) {
            out.push(format!(
                "{file} names the plugin `{id}` (\"{literal}\"): make the code general (a manifest \
                 field, a slot, a host capability) rather than name the plugin; when the word \
                 means something else there, add it to OTHER_SENSE with why"
            ));
        }
    }
    for (file, id) in listed {
        if !found.contains_key(&(file.to_owned(), id.to_owned())) {
            out.push(format!(
                "{file} no longer names `{id}` (or is gone): take it out of OTHER_SENSE / KNOWN"
            ));
        }
    }
    out
}

/// The core production files with their text, by their path from the repository's top. A file
/// that cannot be read fails, rather than being left out of the check.
pub fn core_sources() -> Vec<(String, String)> {
    let mut files = Vec::new();
    rust_files(&root().join("crates"), &mut files);
    files
        .iter()
        .map(|f| (shown(f), f))
        .filter(|(path, _)| is_core_production(path))
        .map(|(path, f)| {
            let text = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{path}: {e}"));
            (path, text)
        })
        .collect()
}

#[test]
fn core_code_names_no_shipped_plugin() {
    let ids = shipped_plugins();
    assert!(
        !ids.is_empty(),
        "no plugins/*/plugin.json was found: the plugins were not read"
    );
    let files = core_sources();
    assert!(files.len() > 100, "core sources found: {}", files.len());
    let problems = problems(&names_in(&files, &ids), OTHER_SENSE, KNOWN);
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn a_plugin_is_named_by_its_id_alone_or_before_a_dot_or_two_underscores() {
    let ids = BTreeSet::from(["files", "git", "claude"].map(str::to_owned));
    let names = |text: &str| -> Vec<String> {
        let files = [("crates/x/src/a.rs".to_owned(), text.to_owned())];
        names_in(&files, &ids)
            .into_keys()
            .map(|(_, id)| id)
            .collect()
    };
    assert_eq!(names("let a = \"git\";"), ["git"]);
    assert_eq!(names("f(\"files.read\")"), ["files"]);
    assert_eq!(names("f(\"claude__status\")"), ["claude"]);
    for word in [
        "filesystem",
        "gitignore",
        "git-x",
        "_git",
        "files_read",
        "Git",
    ] {
        assert!(names(&format!("f(\"{word}\")")).is_empty(), "{word}");
    }
}

#[test]
fn comments_chars_and_test_items_are_not_read_and_the_code_after_them_is() {
    assert!(literals("// \"git\"\n/// \"files\"\n//! \"git\"").is_empty());
    assert!(literals("/* \"git\" /* \"files\" */ \"git\" */ x").is_empty());
    assert_eq!(
        literals("let a = r#\"git.status\"#; let b = r\"files\";"),
        ["git.status", "files"]
    );
    assert_eq!(literals("let a = b\"git\";"), ["git"]);
    assert_eq!(
        literals(r#"let a = "say \"hi\" git"; let b = 1;"#),
        ["say \"hi\" git"]
    );
    // A char holding a quote opens no string; a lifetime is no char.
    assert_eq!(
        literals("let q = '\"'; let e = '\\''; fn f<'a>(x: &'a str) { g(\"files.read\") }"),
        ["files.read"]
    );
    assert_eq!(
        literals("#[serde(rename = \"browser\")] struct A;"),
        ["browser"]
    );
    let module = "fn a() { f(\"one\") }\n#[cfg(test)]\nmod tests {\n    fn t() { f(\"two\"); }\n    \
                  mod inner { const X: &str = \"three\"; }\n}\nfn b() { f(\"four\") }";
    assert_eq!(literals(module), ["one", "four"]);
    let function = "#[cfg(test)]\n#[allow(dead_code)]\nfn helper() -> [u8; 2] { g(\"two\"); [0; 2] }\n\
                    fn b() { f(\"four\") }";
    assert_eq!(literals(function), ["four"]);
    let by_path = "#[cfg(test)]\n#[path = \"x_tests.rs\"]\nmod x;\nconst A: &str = \"after\";";
    assert_eq!(literals(by_path), ["after"]);
    assert_eq!(
        literals("struct S {\n #[cfg(test)]\n a: &'static str,\n b: u8 }\nconst C: &str = \"c\";"),
        ["c"]
    );
    assert!(literals("#![cfg(test)]\nconst A: &str = \"git\";").is_empty());
    assert_eq!(
        literals("#[cfg(not(test))] const A: &str = \"git\";"),
        ["git"]
    );
}

#[test]
fn test_code_and_other_folders_are_not_core_production() {
    assert!(is_core_production("crates/papote-core/src/plugin/host.rs"));
    assert!(is_core_production("crates/papote-server/build.rs"));
    for path in [
        "crates/papote-core/tests/a.rs",
        "crates/papote-core/src/engine/tests.rs",
        "crates/papote-core/src/engine/run_tests.rs",
        "crates/papote-core/benches/b.rs",
        "crates/papote-core/examples/e.rs",
        "crates/papote-core/src/fixtures/f.rs",
        "crates/papote-core/vendor/v.rs",
        "crates/papote-plugin-runner/test-plugin/src/main.rs",
        "crates/papote-plugin-host/lab-plugin/src/lib.rs",
        "crates/papote-guards/tests/guards.rs",
        "plugins/git/backend/src/lib.rs",
    ] {
        assert!(!is_core_production(path), "{path}");
    }
}

#[test]
fn the_tables_fail_on_an_unlisted_case_a_stale_row_and_a_malformed_table() {
    let key = |file: &str, id: &str| (file.to_owned(), id.to_owned());
    let found = Found::from([
        (key("crates/a.rs", "git"), "git".to_owned()),
        (key("crates/a.rs", "files"), "files.read".to_owned()),
    ]);
    let other: &[Row] = &[("crates/a.rs", &["git"], "a program")];
    let known: &[Row] = &[("crates/a.rs", &["files"], "maps tools")];
    assert!(problems(&found, other, known).is_empty());
    let unlisted = problems(&found, &[], known);
    assert_eq!(unlisted.len(), 1);
    assert!(unlisted[0].contains("crates/a.rs") && unlisted[0].contains("`git`"));
    assert!(unlisted[0].contains("\"git\"") && unlisted[0].contains("OTHER_SENSE"));
    let stale: &[Row] = &[
        ("crates/a.rs", &["files", "claude"], "x"),
        ("crates/gone.rs", &["git"], "y"),
    ];
    let stale = problems(&found, other, stale);
    assert_eq!(stale.len(), 2, "{stale:?}");
    assert!(stale.iter().any(|p| p.contains("`claude`")));
    assert!(stale.iter().any(|p| p.contains("crates/gone.rs")));
    let twice: &[Row] = &[
        ("crates/a.rs", &["files"], "x"),
        ("crates/a.rs", &["git"], "y"),
    ];
    assert!(
        problems(&found, &[], twice)
            .iter()
            .any(|p| p.contains("twice"))
    );
    let both: &[Row] = &[("crates/a.rs", &["git", "files"], "x")];
    assert!(
        problems(&found, other, both)
            .iter()
            .any(|p| p.contains("both tables"))
    );
    let unfinished: &[Row] = &[("crates/a.rs", &[], "x"), ("crates/b.rs", &["git"], " ")];
    let unfinished = problems(&Found::new(), unfinished, &[]);
    let needs = |p: &&String| p.contains("needs its ids and a why");
    assert_eq!(unfinished.iter().filter(needs).count(), 2, "{unfinished:?}");
}
