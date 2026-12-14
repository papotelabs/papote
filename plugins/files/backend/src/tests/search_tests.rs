use super::{CannedRg, NoRg, RealRg, Ws};
use crate::pattern::SEARCHED_PLAIN as PLAIN;
use crate::workspace::version_of;
use serde_json::{Value, json};

fn tree() -> Ws {
    Ws::new(
        "search",
        &[
            (".gitignore", b"*.tmp\nbuild/\n"),
            ("src/a.rs", b"fn restart() {}\n// restart again\n"),
            ("src/b.rs", b"fn other() {}\n"),
            ("src/deep/c.rs", b"RESTART\n"),
            ("notes.tmp", b"restart\n"),
            ("build/out.txt", b"restart\n"),
            ("target/debug/x.rs", b"restart\n"),
            ("Cargo.lock", b"restart\n"),
            ("img.bin", b"restart\0\0"),
        ],
    )
}

fn search(ws: &mut Ws, args: Value) -> Value {
    let (text, err) = ws.call_with("search", args, NoRg::default());
    assert!(!err, "{text}");
    serde_json::from_str(&text).unwrap()
}

#[test]
fn without_rg_counts_first_and_says_what_it_skipped() {
    let mut ws = tree();
    let rg = NoRg::default();
    let (text, _) = ws.call_with("search", json!({ "query": "restart" }), rg.clone());
    assert_eq!(rg.calls.get(), 1, "rg was tried first");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["files"],
        json!([
            { "path": "src/a.rs", "count": 2 },
            { "path": "src/deep/c.rs", "count": 1 },
        ])
    );
    assert_eq!(v["matches"], 3);
    assert_eq!(v["skipped"]["excluded"], json!(["Cargo.lock", "target/"]));
    assert_eq!(v["skipped"]["gitignored"], 2);
    assert_eq!(v["skipped"]["binary"], json!(["img.bin"]));
    assert_eq!(v["searchedWith"], "files (without rg: program-missing: rg)");
    assert!(v["files"][0].get("lines").is_none(), "counts only");
}

#[test]
fn lines_case_regex_folders_and_globs() {
    let mut ws = tree();
    let v = search(&mut ws, json!({ "query": "restart", "lines": true, "caseSensitive": true }));
    assert_eq!(
        v["files"],
        json!([{ "path": "src/a.rs", "count": 2, "lines": [
        { "line": 1, "text": "fn restart() {}" }, { "line": 2, "text": "// restart again" } ] }])
    );
    let v = search(&mut ws, json!({ "query": "^fn \\w+\\(", "regex": true }));
    assert_eq!(v["matches"], 2);
    let v = search(&mut ws, json!({ "query": "restart", "path": "src/deep" }));
    assert_eq!(v["files"], json!([{ "path": "src/deep/c.rs", "count": 1 }]));
    let v = search(&mut ws, json!({ "query": "fn", "path": "src/*.rs" }));
    assert_eq!(v["matches"], 2);
    let v = search(&mut ws, json!({ "query": "restart", "path": "**/c.rs" }));
    assert_eq!(v["files"][0]["path"], "src/deep/c.rs");
    // Decision 12: an excluded folder named as the path is searched.
    let v = search(&mut ws, json!({ "query": "restart", "path": "target" }));
    assert_eq!(v["files"], json!([{ "path": "target/debug/x.rs", "count": 1 }]));
    let v = search(&mut ws, json!({ "query": "nothing like it" }));
    assert_eq!(v["note"], "0 files");
    assert!(ws.err("search", json!({ "query": "(", "regex": true })).starts_with("invalid regex"));
    assert!(ws.err("search", json!({ "query": "" })).contains("empty"));
}

#[test]
fn names_lists_files_by_path() {
    let mut ws = tree();
    let v = search(&mut ws, json!({ "query": "\\.rs$", "names": true, "regex": true }));
    assert_eq!(v["files"], json!(["src/a.rs", "src/b.rs", "src/deep/c.rs"]));
    let v = search(&mut ws, json!({ "query": "", "names": true, "path": "src/deep" }));
    assert_eq!(v["files"], json!(["src/deep/c.rs"]));
    assert!(
        ws.err("search", json!({ "query": "a", "names": true, "path": "src/a.rs" }))
            .contains("not one file")
    );
}

#[test]
fn a_plain_query_that_reads_as_a_pattern_and_finds_nothing_says_so() {
    let mut ws = tree();
    // A folder, a glob or no path; one file; names.
    let v = search(&mut ws, json!({ "query": "restart|other" }));
    assert_eq!((&v["matches"], &v["files"]), (&json!(0), &json!([])), "what is searched does not change");
    assert_eq!(v["note"], format!("0 files; {PLAIN}"));
    let v = search(&mut ws, json!({ "query": "restart|other", "path": "src/*.rs", "lines": true }));
    assert_eq!(v["note"], format!("0 files; {PLAIN}"));
    let v = search(&mut ws, json!({ "query": "restart|other", "path": "src/a.rs" }));
    assert_eq!((&v["total"], &v["note"]), (&json!(0), &json!(format!("0 matches; {PLAIN}"))));
    let v = search(&mut ws, json!({ "query": "a\\.rs|b\\.rs", "names": true }));
    assert_eq!((&v["count"], &v["note"]), (&json!(0), &json!(format!("0 files; {PLAIN}"))));
    // With rg too.
    let (text, _) = ws.call_with("search", json!({ "query": "restart|other" }), CannedRg::new(vec![]));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((&v["searchedWith"], &v["note"]), (&json!("rg"), &json!(format!("0 files; {PLAIN}"))));
    // The same queries as patterns find, and say nothing of it.
    let v = search(&mut ws, json!({ "query": "restart|other", "regex": true }));
    assert_eq!((&v["matches"], &v["note"]), (&json!(4), &json!("4 matching lines in 3 files")));
    let v = search(&mut ws, json!({ "query": "a\\.rs|b\\.rs", "names": true, "regex": true }));
    assert_eq!(v["files"], json!(["src/a.rs", "src/b.rs"]));
    assert!(v.get("note").is_none());
}

#[test]
fn no_word_about_plain_text_with_matches_with_regex_or_for_plain_words() {
    let mut ws = Ws::new("search-plain", &[("x.+y.md", b"| a|b |\nfn x() {}\n"), ("b.bin", b"\0a|b")]);
    let silent = |v: &Value| !v["note"].as_str().unwrap_or_default().contains("plain text");
    // Matches: the operator was in the text.
    let v = search(&mut ws, json!({ "query": "a|b" }));
    assert_eq!(v["note"], "1 matching lines in 1 files");
    let v = search(&mut ws, json!({ "query": "a|b", "path": "x.+y.md" }));
    assert_eq!(v["note"], "1 match");
    let v = search(&mut ws, json!({ "query": "x.+y", "names": true }));
    assert!(v["files"] == json!(["x.+y.md"]) && v.get("note").is_none(), "{v}");
    // regex: true and no match.
    for args in [
        json!({ "query": "q|z", "regex": true }),
        json!({ "query": "q|z", "regex": true, "path": "x.+y.md" }),
        json!({ "query": "q|z", "regex": true, "names": true }),
    ] {
        let v = search(&mut ws, args.clone());
        assert!(silent(&v), "{args}: {v}");
    }
    // Plain words and no match.
    let v = search(&mut ws, json!({ "query": "nothing like it" }));
    assert_eq!(v["note"], "0 files");
    let v = search(&mut ws, json!({ "query": "nothing like it", "path": "x.+y.md" }));
    assert_eq!(v["note"], "0 matches");
    let v = search(&mut ws, json!({ "query": "nothing", "names": true }));
    assert_eq!(v["note"], "0 files");
    // A binary file has no count of matches: nothing to say.
    let v = search(&mut ws, json!({ "query": "q|z", "path": "b.bin" }));
    assert!(v["binary"] == true && v.get("note").is_none());
    // The Files tab's own search has a regex switch and no note line: its answer is unchanged.
    let v = ws.handler("search.run", json!({ "query": "q|z" })).unwrap();
    assert_eq!(v["note"], "0 files");
}

#[test]
fn which_plain_queries_read_as_a_pattern() {
    use crate::pattern::reads_as_pattern;
    for q in [
        "shiftKey|ctrlKey|metaKey",
        "ui-tree|ui-list",
        "(a|b)",
        "fn .*restart",
        "x.+y",
        "\\bword\\b",
        "\\d+",
        "foo\\s",
        "\\w+_tests",
        "a\\.rs",
        "call\\(",
        "^fn",
        "\\.rs$",
        "end$",
    ] {
        assert!(reads_as_pattern(q), "{q}");
    }
    for q in [
        "",
        "restart",
        "fn restart() {}",
        "a.rs",
        "Vec<u8>",
        "x * y",
        "a[0]",
        "{ a: 1 }",
        "C:\\projects\\papote",
        // A pipe that is no alternation: a closure, an operator, a table, a shell line.
        "|x|",
        "|a, b| a + b",
        "a || b",
        "| a | b |",
        "ls | wc",
        // An operator's character alone.
        "^",
        "$",
    ] {
        assert!(!reads_as_pattern(q), "{q}");
    }
}

#[test]
fn one_file_answers_lines_total_more_and_version() {
    let log: String = (1..=300)
        .map(|n| if n % 3 == 0 { format!("ERROR {n}\n") } else { format!("ok {n}\n") })
        .collect();
    let mut ws = Ws::new("search-one", &[("logs/server.log", log.as_bytes()), ("b.bin", b"\0ERROR")]);
    let v = search(&mut ws, json!({ "query": "error", "path": "logs/server.log", "maxMatches": 2 }));
    assert_eq!(v["total"], 100);
    assert_eq!(v["more"], 98);
    assert_eq!(v["matches"], json!([{ "line": 3, "text": "ERROR 3" }, { "line": 6, "text": "ERROR 6" }]));
    assert_eq!(v["version"], version_of(log.as_bytes()));
    assert_eq!(v["note"], "100 matches, 2 shown; 98 more: narrow the query or give maxMatches");
    // The default cap is searchMaxMatches, 50.
    let v = search(&mut ws, json!({ "query": "ERROR", "path": "logs/server.log" }));
    assert_eq!(v["matches"].as_array().unwrap().len(), 50);
    // Its version is good for an edit by lines without a read.
    let version = v["version"].as_str().unwrap().to_owned();
    ws.ok_json("edit", json!({ "path": "logs/server.log", "lines": "3", "new": "fixed", "version": version }));
    let v = search(&mut ws, json!({ "query": "binary", "path": "b.bin" }));
    assert_eq!(v["binary"], true);
}

#[test]
fn one_file_context_is_merged_and_marked() {
    let mut ws = Ws::new("search-ctx", &[("a.txt", b"1\nhit\n3\nhit\n5\n6\n7\nhit\n")]);
    let v = search(&mut ws, json!({ "query": "hit", "path": "a.txt", "context": 1 }));
    assert_eq!(
        v["matches"],
        json!([
            { "line": 1, "text": "1" },
            { "line": 2, "text": "hit", "match": true },
            { "line": 3, "text": "3" },
            { "line": 4, "text": "hit", "match": true },
            { "line": 5, "text": "5" },
            { "line": 7, "text": "7" },
            { "line": 8, "text": "hit", "match": true },
        ])
    );
    assert!(v.get("more").is_none());
}

#[test]
fn one_file_works_over_the_read_limit() {
    let big = "z".repeat(1000) + "\n";
    let mut body = big.repeat(400);
    body.push_str("needle\n");
    let mut ws = Ws::new("search-big", &[("big.txt", body.as_bytes())]);
    assert!(ws.err("read", json!({ "path": "big.txt" })).contains("tooLarge"));
    let v = search(&mut ws, json!({ "query": "needle", "path": "big.txt" }));
    assert_eq!(v["matches"], json!([{ "line": 401, "text": "needle" }]));
}

#[test]
fn with_rg_its_counts_and_lines_are_used() {
    let mut ws = tree();
    let match_line = r#"{"type":"match","data":{"path":{"text":"./src/a.rs"},"lines":{"text":"fn restart() {}\n"},"line_number":1}}"#;
    let rg = CannedRg::new(vec!["./src/a.rs\u{0}2\n.\\src\\deep\\c.rs\u{0}1\n", match_line]);
    let (text, err) = ws.call_with("search", json!({ "query": "restart", "lines": true }), rg.clone());
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["searchedWith"], "rg");
    assert_eq!(
        v["files"],
        json!([
            { "path": "src/a.rs", "count": 2, "lines": [{ "line": 1, "text": "fn restart() {}" }] },
            { "path": "src/deep/c.rs", "count": 1, "lines": [] },
        ])
    );
    let counts = rg.args.borrow()[0].clone();
    for a in [
        "--count",
        "--null",
        "-i",
        "-F",
        "!target/",
        "!Cargo.lock".replace("Cargo.lock", "*.lock").as_str(),
        "--hidden",
        "--no-require-git",
    ] {
        assert!(counts.iter().any(|x| x == a), "{a} missing in {counts:?}");
    }
    assert_eq!(&counts[counts.len() - 4..], ["-e", "restart", "--", "."]);
    assert!(rg.args.borrow()[1].contains(&"--json".to_owned()) && rg.args.borrow()[1].contains(&"50".to_owned()));
    // A glob is searched from the workspace, the pattern given to rg.
    let rg = CannedRg::new(vec![]);
    ws.call_with(
        "search",
        json!({ "query": "x", "path": "src/**/*.rs", "caseSensitive": true, "regex": true }),
        rg.clone(),
    );
    let a = rg.args.borrow()[0].clone();
    assert!(
        a.windows(2).any(|w| w == ["--glob", "src/**/*.rs"]) && a.contains(&"-s".to_owned()) && !a.contains(&"-F".to_owned()),
        "{a:?}"
    );
    assert_eq!(a.last().unwrap(), ".");
    // One file never goes to rg.
    let rg = CannedRg::new(vec![]);
    ws.call_with("search", json!({ "query": "x", "path": "src/a.rs" }), rg.clone());
    assert!(rg.args.borrow().is_empty());
}

#[test]
fn the_real_rg_agrees_with_files_own_search() {
    if !RealRg::installed() {
        eprintln!("rg is not installed: skipped");
        return;
    }
    let mut ws = tree();
    let rg = RealRg;
    let (text, _) = ws.call_with("search", json!({ "query": "restart" }), rg.clone());
    let with: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(with["searchedWith"], "rg", "{text}");
    let without = search(&mut ws, json!({ "query": "restart" }));
    assert_eq!(with["files"], without["files"]);
    let (text, _) = ws.call_with("search", json!({ "query": "", "names": true }), rg.clone());
    let with: Value = serde_json::from_str(&text).unwrap();
    let without = search(&mut ws, json!({ "query": "", "names": true }));
    assert_eq!(with["files"], without["files"]);
}
