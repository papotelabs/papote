//! Files' own search (no rg) searches each file as the walk finds it: the shape of the folder
//! where `search.run` once answered nothing, and `walk_each` itself.

use super::Ws;
use crate::limits::Limits;
use crate::walk::{walk, walk_each};
use crate::workspace::Workspace;
use serde_json::json;
use std::time::{Duration, Instant};

const GITIGNORE: &[u8] = b"/.papote/*\n!/.papote/wiki/\n";

fn fixture(name: &str) -> Ws {
    let word: &[u8] = b"the workspace\n";
    Ws::new(
        name,
        &[
            (".gitignore", GITIGNORE),
            ("README.md", word),
            ("crates/a/src/lib.rs", word),
            ("crates/a-b/src/lib.rs", word),
            (".papote/wiki/page.md", word),
            (".papote/qa/scenarios/alpha.md", word),
            ("node_modules/x/index.js", word),
        ],
    )
}

#[test]
fn search_run_without_rg_lists_the_kept_files() {
    let mut ws = fixture("walk-search-run");
    let v = ws.handler("search.run", json!({ "query": "workspace" })).unwrap();
    let mut files: Vec<(String, u64)> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["path"].as_str().unwrap().to_owned(), f["count"].as_u64().unwrap()))
        .collect();
    files.sort();
    // `.papote/wiki/page.md` is left out too: negations in `.gitignore` are not read (ignore.rs).
    let expected: Vec<(String, u64)> = ["README.md", "crates/a-b/src/lib.rs", "crates/a/src/lib.rs"]
        .iter()
        .map(|p| ((*p).to_owned(), 1))
        .collect();
    assert_eq!(files, expected, "{v}");
    assert!(v["searchedWith"].as_str().unwrap().starts_with("files (without rg"), "{v}");
    assert!(v.get("partial").is_none_or(|p| p != true), "{v}");
}

#[test]
fn walk_each_calls_back_the_files_walk_returns() {
    let ws = fixture("walk-each-set");
    let root = Workspace::new(&ws.root);
    let limits = Limits::default();
    let mut seen: Vec<(String, std::path::PathBuf)> = Vec::new();
    let out = walk_each(&root, &limits, "", None, None, &mut |rel, abs| seen.push((rel.to_owned(), abs.to_path_buf())));
    assert!(out.files.is_empty());
    assert!(!out.partial);
    // Each file once.
    let mut sorted = seen.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), seen.len());
    let walked = walk(&root, &limits, "", None, None);
    assert_eq!(sorted, walked.files);
    let rels: Vec<&str> = sorted.iter().map(|(r, _)| r.as_str()).collect();
    // `.gitignore` negations (`!/.papote/wiki/`) are not read (ignore.rs), so the wiki stays out.
    assert_eq!(rels, [".gitignore", "README.md", "crates/a-b/src/lib.rs", "crates/a/src/lib.rs"]);
    assert_eq!(walked.gitignored, out.gitignored);
    assert!(out.excluded.iter().any(|e| e == "node_modules/"), "{:?}", out.excluded);
}

#[test]
fn walk_each_calls_back_in_walk_order_and_honours_a_scope() {
    let ws = fixture("walk-each-order");
    let root = Workspace::new(&ws.root);
    let mut rels = Vec::new();
    walk_each(&root, &Limits::default(), "", None, None, &mut |rel, _| rels.push(rel.to_owned()));
    // The walk's order is by file name inside each folder (`a` before `a-b`), not by whole path.
    let at = |p: &str| rels.iter().position(|r| r == p).unwrap();
    assert!(at("crates/a/src/lib.rs") < at("crates/a-b/src/lib.rs"), "{rels:?}");
    let mut scoped = Vec::new();
    walk_each(&root, &Limits::default(), "crates/a", Some("*.rs"), None, &mut |rel, _| {
        scoped.push(rel.to_owned())
    });
    assert_eq!(scoped, ["crates/a/src/lib.rs"]);
}

#[test]
fn walk_each_keeps_what_it_called_back_when_cut_partway() {
    let ws = fixture("walk-each-cut");
    let root = Workspace::new(&ws.root);
    let until = Instant::now() + Duration::from_millis(20);
    let mut seen = Vec::new();
    let out = walk_each(&root, &Limits::default(), "", None, Some(until), &mut |rel, _| {
        seen.push(rel.to_owned());
        // The first file spends the call's time (a wait for the real condition, not a guess).
        while Instant::now() < until {
            std::hint::spin_loop();
        }
    });
    assert!(out.partial);
    assert_eq!(seen, [".gitignore"]);
}

#[test]
fn walk_each_with_time_already_spent_calls_back_nothing() {
    let ws = fixture("walk-each-late");
    let root = Workspace::new(&ws.root);
    let mut n = 0;
    let out = walk_each(&root, &Limits::default(), "", None, Some(Instant::now()), &mut |_, _| n += 1);
    assert!(out.partial);
    assert_eq!(n, 0);
}
