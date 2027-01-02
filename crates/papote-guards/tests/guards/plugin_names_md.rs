//! The core's Markdown names no shipped plugin, as its code does not (`plugin_names.rs`). The
//! files are the `.md` that a production `include_str!` of `crates/` reads (the agents' files, the
//! rules, the guides the prompts ship, the use-case pages): a new one is covered when it is
//! included. What counts as a case is in `plugin_names_md_scan.rs`; the cases that exist today
//! are in two tables (`plugin_names_md_known.rs`): `KNOWN`, which only shrinks, and
//! `OTHER_SENSE`, for words that are not the plugin there.

use super::plugin_names::{Row, core_sources, shipped_names};
use super::plugin_names_md_known::{KNOWN, OTHER_SENSE};
use super::plugin_names_md_scan::{Case, cases};
use super::plugin_names_scan::include_strs;
use super::support::root;
use std::collections::{BTreeMap, BTreeSet};

/// `path` (from the repository's top, `/`-separated) of the `.md` files the `include_str!` calls
/// of the Rust source `text` of `rs_path` read, each resolved from the folder of `rs_path`.
fn markdown_included(rs_path: &str, text: &str) -> Vec<String> {
    let folder = rs_path.rsplit_once('/').map_or("", |(folder, _)| folder);
    include_strs(text)
        .iter()
        .filter(|rel| rel.ends_with(".md"))
        .map(|rel| {
            let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
            for part in rel.split('/') {
                match part {
                    "" | "." => {}
                    ".." => {
                        let up = parts.pop();
                        assert!(
                            up.is_some(),
                            "{rs_path}: include_str!(\"{rel}\") leaves the repository"
                        );
                    }
                    other => parts.push(other),
                }
            }
            parts.join("/")
        })
        .collect()
}

/// The core's shipped Markdown with its text, by its path: each file once, however many
/// `include_str!` read it. One that cannot be read fails, rather than being left out.
fn core_markdown() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for (path, text) in core_sources() {
        for md in markdown_included(&path, &text) {
            if !files.contains_key(&md) {
                let read = std::fs::read_to_string(root().join(&md));
                files.insert(md.clone(), read.unwrap_or_else(|e| panic!("{md}: {e}")));
            }
        }
    }
    files
}

/// `(file, case)`, each text once per file (its first line).
fn found_in(
    files: &BTreeMap<String, String>,
    plugins: &BTreeMap<String, String>,
) -> Vec<(String, Case)> {
    let mut out = Vec::new();
    for (path, text) in files {
        let mut seen = BTreeSet::new();
        for case in cases(text, plugins) {
            if seen.insert(case.text.clone()) {
                out.push((path.clone(), case));
            }
        }
    }
    out
}

/// Whether the table entry `entry` (a matched text or an id) covers `case`.
fn covers(entry: &str, case: &Case) -> bool {
    entry == case.text || entry == case.id
}

/// What is wrong with the tables against what the Markdown names, one line each: a malformed
/// table, a case no row covers, a row that no longer applies.
fn problems(
    found: &[(String, Case)],
    scanned: &BTreeSet<&str>,
    other: &[Row],
    known: &[Row],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut listed = BTreeSet::new();
    for (name, table) in [("OTHER_SENSE", other), ("KNOWN", known)] {
        let mut files = BTreeSet::new();
        for (file, entries, why) in table {
            if !files.insert(*file) {
                out.push(format!("{name} lists {file} twice: merge its rows"));
            }
            if entries.is_empty() || why.trim().is_empty() {
                out.push(format!(
                    "{name}: the row of {file} needs its words and a why"
                ));
            }
            if !scanned.contains(file) {
                out.push(format!(
                    "{name}: {file} is not one of the scanned Markdown files"
                ));
            }
            for entry in *entries {
                if !listed.insert((*file, *entry)) {
                    out.push(format!(
                        "{file} lists `{entry}` twice, in one row or in both tables: keep it once, \
                         in KNOWN when the text is made for the plugin"
                    ));
                }
            }
        }
    }
    for (file, case) in found {
        if !listed.iter().any(|(f, e)| f == file && covers(e, case)) {
            out.push(format!(
                "{file}:{} names the plugin `{}` (\"{}\"): make the text general (a condition, a \
                 slot or a capability, not the plugin's name); when the word means something \
                 else there, add an OTHER_SENSE row with why",
                case.line, case.id, case.text
            ));
        }
    }
    for (file, entry) in listed {
        let used = found.iter().any(|(f, c)| f == file && covers(entry, c));
        if scanned.contains(file) && !used {
            out.push(format!(
                "{file} no longer has `{entry}`: take it out of OTHER_SENSE / KNOWN"
            ));
        }
    }
    out
}

#[test]
fn core_markdown_names_no_shipped_plugin() {
    let plugins = shipped_names();
    assert!(
        !plugins.is_empty(),
        "no plugins/*/plugin.json was found: the plugins were not read"
    );
    let files = core_markdown();
    let scanned: BTreeSet<&str> = files.keys().map(String::as_str).collect();
    let problems = problems(&found_in(&files, &plugins), &scanned, OTHER_SENSE, KNOWN);
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn the_markdown_the_core_ships_is_found_from_its_include_str() {
    let files = core_markdown();
    let expected = [
        "crates/papote-core/src/agents/assistant.md",
        "crates/papote-core/src/agents/home.md",
        "crates/papote-core/src/agents/agent-writer.md",
        "crates/papote-core/src/agents/settings.md",
        "crates/papote-core/src/agents/workspace-configurator.md",
        "crates/papote-core/src/agents/teacher.md",
        "crates/papote-core/src/rules.md",
        "crates/papote-core/src/permissions.md",
        "crates/papote-core/src/new_workspace.md",
        "crates/papote-core/src/plugin_authoring.md",
        "crates/papote-core/src/workspace_recipes.md",
        "docs/use-cases/software-project.md",
        "docs/use-cases/personal-budget.md",
        "docs/use-cases/trip-planning.md",
    ];
    for path in expected {
        assert!(
            files.contains_key(path),
            "{path} is not among {:?}",
            files.keys()
        );
    }
}

#[test]
fn an_include_str_is_resolved_from_its_file_deduped_and_only_markdown_production_counts() {
    let text = "const A: &str = include_str!(\"../rules.md\");\n\
                const B: &str = include_str!(\"x/./y.md\");\n\
                const C: &str = include_str!(\"../../../../docs/a.md\");\n\
                const D: &str = include_str!(\"data.json\");\n\
                const E: &str = \"not.md\";\n\
                // include_str!(\"comment.md\")\n\
                #[cfg(test)]\nmod tests { const F: &str = include_str!(\"test.md\"); }\n";
    assert_eq!(
        markdown_included("crates/c/src/agents/mod.rs", text),
        [
            "crates/c/src/rules.md",
            "crates/c/src/agents/x/y.md",
            "docs/a.md"
        ]
    );
    assert_eq!(
        markdown_included("lib.rs", "include_str!(\"a/../b.md\")"),
        ["b.md"]
    );
    // The same file through two paths is read once.
    let twice = [
        (
            "crates/c/src/a/mod.rs".to_owned(),
            "include_str!(\"../rules.md\")".to_owned(),
        ),
        (
            "crates/c/src/b.rs".to_owned(),
            "include_str!(\"rules.md\")".to_owned(),
        ),
    ];
    let all: BTreeSet<String> = twice
        .iter()
        .flat_map(|(p, t)| markdown_included(p, t))
        .collect();
    assert_eq!(all.len(), 1);
}

#[test]
fn the_tables_fail_on_an_unlisted_case_a_stale_row_and_a_malformed_table() {
    let case = |line, text: &str, id: &str| Case {
        line,
        text: text.to_owned(),
        id: id.to_owned(),
    };
    let found = vec![
        ("a.md".to_owned(), case(3, "git.push", "git")),
        ("a.md".to_owned(), case(9, "files.read", "files")),
    ];
    let scanned = BTreeSet::from(["a.md", "b.md"]);
    let other: &[Row] = &[("a.md", &["files.read"], "a permission kind")];
    let known: &[Row] = &[("a.md", &["git"], "names the tool")];
    assert!(problems(&found, &scanned, other, known).is_empty());
    let unlisted = problems(&found, &scanned, other, &[]);
    assert_eq!(unlisted.len(), 1, "{unlisted:?}");
    assert!(unlisted[0].contains("a.md:3") && unlisted[0].contains("`git`"));
    assert!(unlisted[0].contains("\"git.push\"") && unlisted[0].contains("OTHER_SENSE"));
    assert!(unlisted[0].contains("make the text general"));
    let stale: &[Row] = &[("a.md", &["git", "claude", "files.write"], "x")];
    let stale = problems(&found, &scanned, other, stale);
    assert_eq!(stale.len(), 2, "{stale:?}");
    assert!(stale.iter().any(|p| p.contains("`claude`")));
    assert!(stale.iter().any(|p| p.contains("`files.write`")));
    let not_scanned: &[Row] = &[("gone.md", &["git"], "y")];
    let not_scanned = problems(&found, &scanned, other, not_scanned);
    assert!(
        not_scanned
            .iter()
            .any(|p| p.contains("gone.md") && p.contains("not one of the scanned"))
    );
    let twice: &[Row] = &[("a.md", &["git"], "x"), ("a.md", &["git"], "y")];
    assert!(
        problems(&found, &scanned, other, twice)
            .iter()
            .any(|p| p.contains("twice"))
    );
    let both: &[Row] = &[("a.md", &["git", "files.read"], "x")];
    assert!(
        problems(&found, &scanned, other, both)
            .iter()
            .any(|p| p.contains("both tables"))
    );
    let unfinished: &[Row] = &[("a.md", &[], "x"), ("b.md", &["git"], " ")];
    let unfinished = problems(&[], &scanned, unfinished, &[]);
    let needs = |p: &&String| p.contains("needs its words and a why");
    assert_eq!(unfinished.iter().filter(needs).count(), 2, "{unfinished:?}");
}
