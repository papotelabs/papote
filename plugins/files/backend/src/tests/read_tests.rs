use super::Ws;
use crate::workspace::version_of;
use serde_json::{Value, json};

#[test]
fn reads_a_whole_file_numbered_with_its_version() {
    let mut ws = Ws::new("read-whole", &[("src/a.rs", b"fn a() {}\n\nfn b() {}\n")]);
    let (text, err) = ws.call("read", json!({ "path": "src/a.rs" }));
    assert!(!err, "{text}");
    let v = version_of(b"fn a() {}\n\nfn b() {}\n");
    assert_eq!(v.len(), 12);
    assert_eq!(text, format!("src/a.rs · 3 lines · version {v}\n1\tfn a() {{}}\n2\t\n3\tfn b() {{}}\n"));
}

#[test]
fn reads_a_range_and_says_where_the_file_ends() {
    let body: String = (1..=10).map(|n| format!("line {n}\r\n")).collect();
    let mut ws = Ws::new("read-range", &[("log.txt", body.as_bytes())]);
    let (text, _) = ws.call("read", json!({ "path": "log.txt", "from": 3, "to": 4 }));
    assert!(text.starts_with("log.txt · lines 3-4 of 10 · version "), "{text}");
    assert!(text.ends_with("3\tline 3\n4\tline 4\n"), "{text}");
    let (text, _) = ws.call("read", json!({ "path": "log.txt", "from": 9, "to": 20 }));
    assert!(text.contains("10\tline 10\n(the file ends at line 10)"), "{text}");
    let err = ws.err("read", json!({ "path": "log.txt", "from": 11 }));
    assert_eq!(err, "range outside the file: it has 10 lines");
    let err = ws.err("read", json!({ "path": "log.txt", "from": 4, "to": 2 }));
    assert!(err.contains("after"), "{err}");
}

#[test]
fn refuses_a_whole_file_over_the_read_limit_but_reads_its_ranges() {
    let line = "x".repeat(99) + "\n";
    let big = line.repeat(3000); // 300 000 bytes, over 256 KB
    let mut ws = Ws::new("read-big", &[("big.log", big.as_bytes())]);
    let err = ws.err("read", json!({ "path": "big.log" }));
    let v: Value = serde_json::from_str(&err).unwrap();
    assert_eq!(v["tooLarge"], "over maxReadKB 256");
    assert_eq!(v["lines"], 3000);
    assert_eq!(v["size"], "293.0 KB");
    assert_eq!(v["hint"], "read a line range, or files.search in it");
    assert_eq!(v["version"], version_of(big.as_bytes()));
    let (text, err) = ws.call("read", json!({ "path": "big.log", "from": 2999 }));
    assert!(!err && text.contains("lines 2999-3000 of 3000"), "{text}");
}

#[test]
fn cuts_a_range_that_would_pass_the_read_limit() {
    let line = "y".repeat(1023) + "\n";
    let mut ws = Ws::new("read-cut", &[("big.txt", line.repeat(400).as_bytes())]);
    let (text, err) = ws.call("read", json!({ "path": "big.txt", "from": 1, "to": 400 }));
    assert!(!err);
    assert!(text.contains("lines 1-256 of 400"), "{}", &text[..80]);
    assert!(text.ends_with("(cut after line 256: the answer would pass maxReadKB 256; read from 257)\n"));
}

#[test]
fn binary_is_a_nul_in_the_first_8_kb() {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&[0, 0, 0, 13]);
    let mut late_nul = vec![b'a'; 8 * 1024];
    late_nul.push(0);
    let mut ws = Ws::new("read-binary", &[("logo.png", &png), ("late.txt", &late_nul), ("latin.txt", b"caf\xe9\n")]);
    let v: Value = serde_json::from_str(&ws.call("read", json!({ "path": "logo.png" })).0).unwrap();
    assert_eq!(v["binary"], true);
    assert_eq!(v["type"], "PNG image");
    assert_eq!(v["size"], "12 B");
    assert_eq!(v["version"], version_of(&png));
    // A NUL past the first 8 KB: text.
    let (text, err) = ws.call("read", json!({ "path": "late.txt" }));
    assert!(!err && text.starts_with("late.txt · 1 line"), "{}", &text[..40]);
    // Invalid UTF-8 without a NUL: text, decoded with a guess.
    let (text, _) = ws.call("read", json!({ "path": "latin.txt" }));
    assert!(text.contains("(not UTF-8: shown as Latin-1, a guess)\n1\tcafé\n"), "{text}");
}

#[test]
fn outlines_headings_blocks_or_the_ends_of_a_file() {
    let md = "# Title\ntext\n```\n# not a heading\n```\n## Part\nmore\n";
    let rs = "use std::fs;\n\n#[test]\nfn a() {\n    x();\n}\n\npub struct B {\n    c: u8,\n}\n";
    let log: String = (1..=20).map(|n| format!("entry {n}\n")).collect();
    let mut ws = Ws::new("read-outline", &[("a.md", md.as_bytes()), ("a.rs", rs.as_bytes()), ("x.log", log.as_bytes())]);
    let v = ws.ok_json("read", json!({ "path": "a.md", "outline": true }));
    assert_eq!(
        v["symbols"],
        json!([
            { "kind": "heading", "name": "Title", "from": 1, "to": 5, "depth": 0 },
            { "kind": "heading", "name": "Part", "from": 6, "to": 7, "depth": 1 },
        ])
    );
    let v = ws.ok_json("read", json!({ "path": "a.rs", "outline": true }));
    let names: Vec<&str> = v["symbols"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["fn a() {", "pub struct B {"]);
    assert_eq!(v["symbols"][0]["to"], 6);
    // Decision 14: no symbols, the line count, size and the first and last five lines.
    let v = ws.ok_json("read", json!({ "path": "x.log", "outline": true }));
    assert_eq!(v["lines"], 20);
    assert_eq!(v["first"].as_array().unwrap().len(), 5);
    assert_eq!(v["last"][4], json!({ "line": 20, "text": "entry 20" }));
    let err = ws.err("read", json!({ "path": "a.md", "outline": true, "from": 1 }));
    assert!(err.contains("apart"), "{err}");
}

#[test]
fn errors_name_the_path_and_stay_in_the_workspace() {
    let mut ws = Ws::new("read-errors", &[("src/a.txt", b"a")]);
    assert_eq!(ws.err("read", json!({ "path": "nope.txt" })), "file not found: nope.txt");
    assert!(ws.err("read", json!({ "path": "../outside.txt" })).contains("outside the workspace"));
    assert!(ws.err("read", json!({ "path": "/etc/hosts" })).contains("outside the workspace"));
    assert!(ws.err("read", json!({ "path": "C:\\Windows\\win.ini" })).contains("outside the workspace"));
    assert!(ws.err("read", json!({ "path": "src" })).contains("is a folder"));
    assert!(
        ws.err("read", json!({ "path": "src/a.txt", "bogus": 1 }))
            .contains("unknown argument \"bogus\"")
    );
    // `..` that stays inside is fine; `\` is a separator.
    let (text, err) = ws.call("read", json!({ "path": "src\\..\\src/./a.txt" }));
    assert!(!err && text.starts_with("src/a.txt · 1 line"), "{text}");
    let ws_root = ws.root.clone();
    std::fs::remove_dir_all(&ws_root).unwrap();
    assert!(ws.err("read", json!({ "path": "src/a.txt" })).starts_with("workspace folder missing"));
}
