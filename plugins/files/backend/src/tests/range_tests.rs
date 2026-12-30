//! The `ranges` of `search.file`'s lines (wiki: Files search redesign, slice 2), and the
//! agent's `files.search`, which never carries them.

use super::{CannedRg, Ws};
use crate::limits::Limits;
use crate::ranges::MAX_RANGES;
use serde_json::{Value, json};

fn file(ws: &mut Ws, args: Value) -> Value {
    ws.handler("search.file", args).unwrap()
}

/// `(line, text, ranges)` of each line of a `search.file` answer.
fn lines(v: &Value) -> Vec<(u64, String, Value)> {
    v["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["line"].as_u64().unwrap(), m["text"].as_str().unwrap().to_owned(), m["ranges"].clone()))
        .collect()
}

#[test]
fn each_line_carries_its_matches_as_utf16_columns() {
    let body = "  let maxMatches = max;\r\né😀 max 😀max\r\nnone here\nMAX\n".as_bytes();
    let mut ws = Ws::new("ranges-plain", &[("a.rs", body)]);
    let v = file(&mut ws, json!({ "path": "a.rs", "query": "max" }));
    assert_eq!(
        lines(&v),
        vec![
            // CRLF: the `\r` is not part of the text, nor of a range.
            (1, "  let maxMatches = max;".into(), json!([[6, 9], [19, 22]])),
            // é is one UTF-16 unit, 😀 two.
            (2, "é😀 max 😀max".into(), json!([[4, 7], [10, 13]])),
            (4, "MAX".into(), json!([[0, 3]])),
        ]
    );
    let v = file(&mut ws, json!({ "path": "a.rs", "query": "max", "caseSensitive": true }));
    assert_eq!(v["matches"][1]["ranges"], json!([[4, 7], [10, 13]]));
    assert_eq!(v["total"], 2);
    let v = file(&mut ws, json!({ "path": "a.rs", "query": "m\\w+s", "regex": true }));
    assert_eq!(lines(&v), vec![(1, "  let maxMatches = max;".into(), json!([[6, 16]]))]);
}

#[test]
fn a_line_not_utf8_is_ranged_as_the_latin1_text_sent() {
    // 0xE9 alone is not UTF-8: the line is read as Latin-1, "café x", é one unit.
    let mut ws = Ws::new("ranges-latin1", &[("l.txt", b"caf\xe9 x\n")]);
    let v = file(&mut ws, json!({ "path": "l.txt", "query": "x" }));
    assert_eq!(lines(&v), vec![(1, "café x".into(), json!([[5, 6]]))]);
}

#[test]
fn empty_matches_count_as_lines_without_a_range() {
    let mut ws = Ws::new("ranges-empty", &[("e.txt", b"abc\nbb\n")]);
    let v = file(&mut ws, json!({ "path": "e.txt", "query": "^", "regex": true }));
    assert_eq!(v["total"], 2);
    assert_eq!(v["matches"][0]["ranges"], json!([]));
    let v = file(&mut ws, json!({ "path": "e.txt", "query": "b*", "regex": true }));
    assert_eq!(v["matches"][0]["ranges"], json!([[1, 2]]));
    assert_eq!(v["matches"][1]["ranges"], json!([[0, 2]]));
}

#[test]
fn a_cut_line_keeps_only_what_shows_before_its_ellipsis() {
    let cap = Limits::default().line_cap(Limits::default().search_max_matches);
    // A match at the start, one across the cut, one past it.
    let line = format!("key{}key{}key", "-".repeat(cap - 5), "-".repeat(50));
    let mut ws = Ws::new("ranges-cut", &[("long.txt", line.as_bytes())]);
    let v = file(&mut ws, json!({ "path": "long.txt", "query": "key" }));
    let text = v["matches"][0]["text"].as_str().unwrap();
    assert!(text.ends_with('…') && text.len() == cap + '…'.len_utf8(), "cut at {cap}");
    assert_eq!(v["matches"][0]["ranges"], json!([[0, 3], [cap - 2, cap]]));
}

#[test]
fn very_many_matches_on_one_line_are_bounded() {
    let line = "ab ".repeat(1000);
    let mut ws = Ws::new("ranges-many", &[("m.txt", line.as_bytes())]);
    let v = file(&mut ws, json!({ "path": "m.txt", "query": "ab" }));
    let found = v["matches"][0]["ranges"].as_array().unwrap();
    assert_eq!(found.len(), MAX_RANGES);
    assert_eq!(found[1], json!([3, 5]));
}

#[test]
fn context_lines_have_no_range() {
    let mut ws = Ws::new("ranges-ctx", &[("c.txt", b"one\nhit\nthree\n")]);
    ws.settings(&json!({ "searchContext": 1 }));
    let v = file(&mut ws, json!({ "path": "c.txt", "query": "hit" }));
    assert_eq!(
        v["matches"],
        json!([
            { "line": 1, "text": "one", "ranges": [] },
            { "line": 2, "text": "hit", "match": true, "ranges": [[0, 3]] },
            { "line": 3, "text": "three", "ranges": [] },
        ])
    );
}

#[test]
fn rg_or_not_the_answer_is_the_same_and_one_file_never_runs_rg() {
    let mut ws = Ws::new("ranges-rg", &[("a.rs", b"fn restart() { restart(); }\n")]);
    let without = file(&mut ws, json!({ "path": "a.rs", "query": "restart" }));
    let rg = CannedRg::new(vec![]);
    let msg = json!({ "jsonrpc": "2.0", "id": 4, "method": "search.file", "params": { "path": "a.rs", "query": "restart" } });
    let answer: Value = serde_json::from_str(&ws.send_with(&msg, rg.clone()).unwrap()).unwrap();
    assert_eq!(answer["result"], without);
    assert!(rg.args.borrow().is_empty());
    assert_eq!(without["matches"][0]["ranges"], json!([[3, 10], [15, 22]]));
}

#[test]
fn the_agents_search_has_no_ranges() {
    let mut ws = Ws::new("ranges-agent", &[("src/a.rs", b"fn restart() {}\n")]);
    // One file, with and without context.
    let v = ws.ok_json("search", json!({ "query": "restart", "path": "src/a.rs" }));
    assert_eq!(v["matches"], json!([{ "line": 1, "text": "fn restart() {}" }]));
    let v = ws.ok_json("search", json!({ "query": "restart", "path": "src/a.rs", "context": 1 }));
    assert_eq!(v["matches"], json!([{ "line": 1, "text": "fn restart() {}", "match": true }]));
    // Across files, by the walk and by rg.
    let v = ws.ok_json("search", json!({ "query": "restart", "lines": true }));
    assert_eq!(v["files"][0]["lines"], json!([{ "line": 1, "text": "fn restart() {}" }]));
    let hit = r#"{"type":"match","data":{"path":{"text":"./src/a.rs"},"lines":{"text":"fn restart() {}\n"},"line_number":1,"submatches":[{"match":{"text":"restart"},"start":3,"end":10}]}}"#;
    let (text, err) = ws.call_with(
        "search",
        json!({ "query": "restart", "lines": true }),
        CannedRg::new(vec!["./src/a.rs\u{0}1\n", hit]),
    );
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["files"][0]["lines"], json!([{ "line": 1, "text": "fn restart() {}" }]));
}
