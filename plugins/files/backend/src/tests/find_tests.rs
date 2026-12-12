//! `editor.find` (window mode's find over the disk), the JavaScript regex translation, and the
//! kept index that makes `editor.read` and `editor.find` cheap on a large file.

use super::Ws;
use crate::find::{self, Cursor, Finder, Options};
use crate::index;
use crate::jsregex::translate;
use serde_json::{Value, json};
use std::fs::File;
use std::time::{Duration, SystemTime};

fn opts(case_sensitive: bool, whole_word: bool, regexp: bool) -> Options {
    Options {
        case_sensitive,
        whole_word,
        regexp,
    }
}

fn line(query: &str, o: Options, text: &str) -> Vec<(usize, usize)> {
    Finder::new(query, o).unwrap().line(text)
}

/// The whole scan, slice by slice: the matches and the number of calls.
fn scan_all(ws: &mut Ws, path: &str, query: &str, options: Value) -> (Vec<(u64, u64, u64)>, usize) {
    let version = ws.handler("editor.open", json!({ "path": path })).unwrap()["version"].clone();
    let (mut all, mut calls, mut cursor) = (Vec::new(), 0, None::<String>);
    loop {
        let mut p = json!({ "path": path, "version": version, "query": query, "options": options });
        if let Some(c) = &cursor {
            p["cursor"] = json!(c);
        }
        let a = ws.handler("editor.find", p).unwrap();
        calls += 1;
        assert_eq!(a["version"], version);
        for m in a["matches"].as_array().unwrap() {
            all.push((m["line"].as_u64().unwrap(), m["from"].as_u64().unwrap(), m["to"].as_u64().unwrap()));
        }
        if a["done"] == true {
            assert!(a.get("cursor").is_none());
            return (all, calls);
        }
        cursor = Some(a["cursor"].as_str().unwrap().to_owned());
    }
}

#[test]
fn plain_queries_match_as_codemirror_does() {
    let any = opts(false, false, false);
    assert_eq!(line("ab", any, "xABab"), [(1, 3), (3, 5)]);
    assert_eq!(line("ab", opts(true, false, false), "xABab"), [(3, 5)]);
    assert_eq!(line("aa", any, "aaaa"), [(0, 2), (2, 4)], "no overlap");
    assert_eq!(line(r"a\tb", any, "a\tb"), [(0, 3)], "\\t is unquoted");
    assert_eq!(line("a.b", any, "axb a.b"), [(4, 7)], "a plain query is literal");
}

#[test]
fn columns_are_utf16_units() {
    // "é" is 2 bytes and 1 unit; "😀" is 4 bytes and 2 units.
    assert_eq!(line("x", opts(false, false, false), "é😀x"), [(3, 4)]);
}

#[test]
fn whole_word_keeps_matches_whose_ends_are_not_inside_a_word() {
    let ww = opts(false, true, false);
    assert_eq!(line("foo", ww, "foo food _foo foo_ (foo) éfoo"), [(0, 3), (20, 23)]);
    // A refused string match is retried one character on, as CodeMirror's string cursor does.
    assert_eq!(line("aa", ww, "aaa aa"), [(4, 6)]);
    // A query that is not a word itself: only its word ends count.
    assert_eq!(line("-x", ww, "a-x -xy"), [(1, 3)]);
}

#[test]
fn regexes_follow_javascript() {
    let re = opts(true, false, true);
    // \w and \d are ASCII in JavaScript: "é" is not a word character.
    assert_eq!(line(r"\w+", re, "café"), [(0, 3)]);
    assert_eq!(line(r"\d", re, "٣1"), [(1, 2)]);
    assert_eq!(line(r"\bb", re, "éb ab b"), [(1, 2), (6, 7)]);
    // Empty matches count, but not one right after a match.
    assert_eq!(line("x*", re, "ax"), [(0, 0), (1, 2)]);
    assert_eq!(line("^", re, "abc"), [(0, 0)]);
    assert_eq!(line(r"[\]a-]", re, "]-a"), [(0, 1), (1, 2), (2, 3)]);
    assert_eq!(line(r"A\u{42}", re, "AB"), [(0, 2)]);
}

#[test]
fn javascript_classes_translate_to_rust() {
    assert_eq!(translate(r"[\d\W]").unwrap(), "[0-9[^0-9A-Za-z_]]");
    assert_eq!(translate("[a[&~]").unwrap(), r"[a\[\&\~]");
    assert_eq!(translate("[]x[^]").unwrap(), r"[^\s\S]x[\s\S]");
    assert_eq!(translate(r"a\/b(?<n>c)").unwrap(), "a/b(?<n>c)");
    assert_eq!(translate(r"\cJ\0").unwrap(), r"\x{a}\x00");
    for js in [r"[\d\W]x\bq\B", "[a[&~]", r"\cJ\0", "[]x[^]", r"\.\*\(\$\{"] {
        let rust = translate(js).unwrap();
        assert!(regex::Regex::new(&rust).is_ok(), "{js} as {rust}");
    }
}

#[test]
fn look_around_and_back_references_are_bad_queries() {
    for q in ["a(?=b)", "a(?!b)", "(?<=a)b", "(?<!a)b", r"(a)\1", r"(?<x>a)\k<x>"] {
        let err = Finder::new(q, opts(false, false, true)).err().unwrap_or_else(|| panic!("{q} compiled"));
        assert!(err.starts_with("bad-query: no ") && err.ends_with(" in a large file"), "{q}: {err}");
    }
    assert!(Finder::new("(", opts(false, false, true)).err().unwrap().starts_with("bad-query: "));
}

#[test]
fn find_numbers_lines_as_read_does() {
    let mut ws = Ws::new("find-lines", &[("a.txt", b"\xef\xbb\xbfab\r\nxx\r\ncaf\xe9 ab\n")]);
    let (all, _) = scan_all(&mut ws, "a.txt", "ab", json!({ "caseSensitive": false, "wholeWord": false, "regexp": false }));
    // The BOM is left out of line 1; line 3 is Latin-1 ("café ab").
    assert_eq!(all, [(1, 0, 2), (3, 5, 7)]);
    // The empty line after the final break is searched too.
    let (empty, _) = scan_all(&mut ws, "a.txt", "^$", json!({ "regexp": true }));
    assert_eq!(empty, [(4, 0, 0)]);
}

#[test]
fn a_scan_comes_in_slices_of_at_most_500_matches() {
    let body: String = (0..1200).map(|i| format!("x line {i}\n")).collect::<String>() + &"x".repeat(700);
    let mut ws = Ws::new("find-slices", &[("big.txt", body.as_bytes())]);
    let (all, calls) = scan_all(&mut ws, "big.txt", "x", json!({ "caseSensitive": true, "wholeWord": false, "regexp": false }));
    assert_eq!(all.len(), 1900);
    assert_eq!(calls, 4, "500 + 500 + 500 + 400");
    // A line with more matches than room is split, and nothing is lost or repeated.
    let last: Vec<_> = all.iter().filter(|m| m.0 == 1201).collect();
    assert_eq!(last.len(), 700);
    assert!(all.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1)));
}

#[test]
fn a_slice_stops_on_its_time_budget_and_counts_lines_scanned() {
    let body: String = (0..5000).map(|i| format!("{i}\n")).collect();
    let ws = Ws::new("find-budget", &[("a.txt", body.as_bytes())]);
    let path = ws.path("a.txt");
    let idx = index::index(&path).unwrap();
    let finder = Finder::new("7", opts(false, false, false)).unwrap();
    let slice = find::scan_slice(&path, &idx, &finder, Cursor { line: 1, offset: 0, skip: 0 }, 500, Duration::ZERO).unwrap();
    // A zero budget still scans one line, so a scan always moves on.
    assert_eq!(slice.scanned, 1);
    assert_eq!(slice.next, Some(Cursor { line: 2, offset: 2, skip: 0 }));
}

#[test]
fn a_changed_file_answers_its_new_version() {
    let mut ws = Ws::new("find-changed", &[("a.txt", b"one\n")]);
    let v = ws.handler("editor.open", json!({ "path": "a.txt" })).unwrap()["version"].clone();
    std::fs::write(ws.path("a.txt"), b"two\n").unwrap();
    let a = ws
        .handler("editor.find", json!({ "path": "a.txt", "version": v, "query": "o", "options": {} }))
        .unwrap();
    assert_ne!(a["version"], v);
    assert_eq!((a["done"].clone(), a["matches"].clone()), (json!(true), json!([])));
    let bad = ws.handler(
        "editor.find",
        json!({ "path": "a.txt", "version": a["version"], "query": "(", "options": { "regexp": true } }),
    );
    assert!(bad.unwrap_err().starts_with("bad-query: "));
    let cursor = ws.handler(
        "editor.find",
        json!({ "path": "a.txt", "version": a["version"], "query": "o", "options": {}, "cursor": "x" }),
    );
    assert!(cursor.unwrap_err().contains("bad cursor"));
}

/// Sets a file's modification time `secs` seconds in the past.
fn age(path: &std::path::Path, secs: u64) -> SystemTime {
    let t = SystemTime::now() - Duration::from_secs(secs);
    File::options().write(true).open(path).unwrap().set_modified(t).unwrap();
    t
}

#[test]
fn a_settled_file_keeps_its_version_until_its_size_or_time_changes() {
    index::forget_all();
    let ws = Ws::new("index-kept", &[("a.txt", b"aaaa\n")]);
    let path = ws.path("a.txt");
    let t = age(&path, 60);
    let first = index::index(&path).unwrap().version.clone();
    // Same size, same time: the kept version answers, without reading the file (which shows
    // it: the content differs).
    std::fs::write(&path, b"bbbb\n").unwrap();
    File::options().write(true).open(&path).unwrap().set_modified(t).unwrap();
    assert_eq!(index::index(&path).unwrap().version, first);
    // Another time: hashed again.
    age(&path, 30);
    let second = index::index(&path).unwrap().version.clone();
    assert_ne!(second, first);
    assert_eq!(second, crate::workspace::version_of(b"bbbb\n"));
}

#[test]
fn a_recent_file_is_hashed_at_every_call() {
    index::forget_all();
    let ws = Ws::new("index-racy", &[("a.txt", b"aaaa\n")]);
    let path = ws.path("a.txt");
    let first = index::index(&path).unwrap().version.clone();
    std::fs::write(&path, b"bbbb\n").unwrap();
    assert_ne!(index::index(&path).unwrap().version, first);
}

#[test]
fn a_read_seeks_through_the_kept_index() {
    index::forget_all();
    let body: String = (1..=5000).map(|i| format!("line {i}\n")).collect();
    let mut ws = Ws::new("index-seek", &[("a.txt", body.as_bytes())]);
    age(&ws.path("a.txt"), 60);
    let v = ws.handler("editor.open", json!({ "path": "a.txt" })).unwrap()["version"].clone();
    let p = ws
        .handler("editor.read", json!({ "path": "a.txt", "version": v, "from": 3000, "to": 3002 }))
        .unwrap();
    assert_eq!(p["text"], "line 3000\nline 3001\nline 3002");
    let end = ws
        .handler("editor.read", json!({ "path": "a.txt", "version": v, "from": 4999, "to": 9000 }))
        .unwrap();
    assert_eq!((end["to"].clone(), end["text"].clone()), (json!(5001), json!("line 4999\nline 5000\n")));
    let idx = index::index(&ws.path("a.txt")).unwrap();
    assert_eq!((idx.lines(), idx.seek_point(3000).0), (5001, 2049));
}
