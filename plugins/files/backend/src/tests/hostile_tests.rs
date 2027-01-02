//! What a hostile agent, tab or host sends: paths that climb out or name devices, control and
//! bidirectional characters, very long names, glob and regex patterns written to blow up, and
//! messages of the wrong shape. Each must end in an error or a plain answer, never a panic, a
//! hang, or a file outside the workspace.

use super::Ws;
use crate::ignore::{glob_match, parse_all, path_glob_match};
use crate::jsregex::translate;
use crate::textdiff;
use crate::workspace::normalize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn within(limit: Duration, started: Instant) {
    assert!(started.elapsed() < limit, "took {:?}", started.elapsed());
}

#[test]
fn normalize_refuses_every_way_out_of_the_workspace() {
    for path in [
        "..",
        "../x",
        "a/../..",
        "a/b/../../..",
        "./../x",
        "/etc/passwd",
        "//server/share",
        "~",
        "~root/x",
        "C:",
        "C:\\x",
        "c:/x",
        "z:x",
        "1:",
        "/",
    ] {
        assert!(normalize(path).is_none(), "{path:?} should be refused");
    }
}

#[test]
fn resolve_reads_a_backslash_as_a_separator_so_it_refuses_the_same_ways_out() {
    let ws = Ws::new("normalize-backslash", &[("a.txt", b"x")]);
    let workspace = crate::workspace::Workspace::new(&ws.root);
    for path in ["\\etc\\passwd", "\\\\server\\share\\x", "..\\..\\x", "a\\..\\..\\x", " ../x", "\t../x\n"] {
        assert!(workspace.resolve(path).is_err(), "{path:?} should be refused");
    }
    assert_eq!(workspace.resolve("a\\.\\b").unwrap().rel, "a/b");
}

#[test]
fn normalize_keeps_odd_but_inside_names() {
    assert_eq!(normalize("a/./b//c/"), Some(vec!["a", "b", "c"]));
    assert_eq!(normalize("a/b/../c"), Some(vec!["a", "c"]));
    assert_eq!(normalize(""), Some(vec![]));
    assert_eq!(normalize("a\u{202e}b/\u{0}c"), Some(vec!["a\u{202e}b", "\u{0}c"]));
    // Dots that are not `.` or `..` are names.
    assert_eq!(normalize("..../x"), Some(vec!["....", "x"]));
    assert_eq!(normalize("a/.../b"), Some(vec!["a", "...", "b"]));
    let long = "x".repeat(100_000);
    assert_eq!(normalize(&long).map(|p| p.len()), Some(1));
    let deep = "a/".repeat(50_000);
    assert_eq!(normalize(&deep).map(|p| p.len()), Some(50_000));
    let climb = "../".repeat(50_000);
    assert!(normalize(&climb).is_none());
}

#[test]
fn tools_refuse_hostile_paths_without_touching_anything_outside() {
    let mut ws = Ws::new("hostile-paths", &[("a.txt", b"one\n")]);
    let outside = ws.root.parent().unwrap().join(format!("papote-hostile-outside-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&outside);
    let name = outside.file_name().unwrap().to_string_lossy().into_owned();
    let climbing = [
        format!("../{name}"),
        format!("a/../../{name}"),
        format!("..\\{name}"),
        outside.to_string_lossy().into_owned(),
    ];
    for path in &climbing {
        for tool in ["read", "write", "edit", "delete"] {
            let args = match tool {
                "write" => json!({ "path": path, "content": "pwned" }),
                "edit" => json!({ "path": path, "old": "a", "new": "b" }),
                _ => json!({ "path": path }),
            };
            let (text, err) = ws.call(tool, args);
            assert!(err, "{tool} {path:?} should fail: {text}");
        }
    }
    assert!(!outside.exists(), "a write reached outside the workspace");
    assert_eq!(ws.file("a.txt"), "one\n");
}

#[test]
fn tools_take_control_and_bidirectional_names_as_plain_names_or_refuse_them() {
    let mut ws = Ws::new("hostile-names", &[("a.txt", b"one\n")]);
    let names = [
        "a\u{0}b.txt",
        "evil\u{202e}txt.exe",
        "tab\there.txt",
        "new\nline.txt",
        "x\u{2066}y",
        "\u{feff}bom",
        "a:b",
        "con",
        "nul.txt",
        "aux",
        "trail. ",
        "q?.txt",
        "s*.txt",
        "p|q",
    ];
    for name in names {
        let (text, err) = ws.call("write", json!({ "path": name, "content": "x" }));
        if err {
            assert!(!text.is_empty(), "{name:?}: empty error");
        }
        // Whatever was written, the folder still lists, and only inside the workspace.
        let listing = ws.handler("tree.list", json!({})).unwrap();
        assert!(listing["entries"].is_array(), "{name:?}: {listing}");
    }
    assert_eq!(ws.file("a.txt"), "one\n");
    let strays: Vec<_> = std::fs::read_dir(ws.root.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains("evil"))
        .collect();
    assert!(strays.is_empty());
}

#[test]
fn a_name_of_a_hundred_thousand_characters_is_an_error_not_a_panic() {
    let mut ws = Ws::new("hostile-long", &[("a.txt", b"x")]);
    let (_, err) = ws.call("write", json!({ "path": "n".repeat(100_000), "content": "x" }));
    assert!(err);
    let (_, err) = ws.call("read", json!({ "path": "n".repeat(100_000) }));
    assert!(err);
    let (_, err) = ws.call("read", json!({ "path": "d/".repeat(5_000) + "f.txt" }));
    assert!(err);
}

#[test]
fn tool_arguments_of_the_wrong_type_are_refused() {
    let mut ws = Ws::new("hostile-args", &[("a.txt", b"one\n")]);
    let wrong: [Value; 8] = [
        json!(null),
        json!(7),
        json!(true),
        json!([]),
        json!({}),
        json!([1]),
        json!({ "k": 1 }),
        json!("a.txt"),
    ];
    for tool in ["read", "search", "edit", "write", "delete"] {
        for args in &wrong {
            let (_, err) = ws.call(tool, args.clone());
            assert!(err, "{tool} with {args} should be refused");
        }
        for bad in [json!(null), json!(1), json!(true), json!([]), json!({ "a": 1 })] {
            let (_, err) = ws.call(tool, json!({ "path": bad, "query": bad, "old": bad, "new": bad, "content": bad }));
            assert!(err, "{tool} with {bad} fields should be refused");
        }
    }
    assert_eq!(ws.file("a.txt"), "one\n");
}

#[test]
fn numbers_that_do_not_fit_are_refused_or_clamped() {
    let mut ws = Ws::new("hostile-numbers", &[("a.txt", b"one\ntwo\n")]);
    for n in [json!(-1), json!(0), json!(1.5), json!(1e300), json!(u64::MAX), json!(i64::MIN), json!("3")] {
        // Answered either way; what matters is that it returns.
        let _ = ws.call("read", json!({ "path": "a.txt", "from": n, "to": n }));
        let _ = ws.call("search", json!({ "query": "one", "maxMatches": n, "context": n }));
    }
    let (_, err) = ws.call("search", json!({ "query": "one", "context": 1e300 }));
    assert!(err);
}

#[test]
fn handlers_answer_a_message_of_the_wrong_shape_with_an_answer_or_an_error() {
    let mut ws = Ws::new("hostile-handlers", &[("a.txt", b"one\n")]);
    let methods = [
        "tree.list",
        "file.info",
        "editor.read",
        "editor.version",
        "editor.recreate",
        "editor.dirty",
        "editor.proposals",
        "proposal.open",
        "sent.keep",
        "sent.info",
        "sent.open",
        "sent.read",
        "files.find",
        "search.run",
        "search.file",
    ];
    let shapes = [
        json!(null),
        json!(7),
        json!("x"),
        json!([]),
        json!({ "path": 7 }),
        json!({ "path": null }),
        json!({ "path": ["a"] }),
        json!({ "path": "../../x" }),
    ];
    for method in methods {
        for params in &shapes {
            // The call comes back as a well formed JSON-RPC answer (`handler` asserts the id).
            let _ = ws.handler(method, params.clone());
        }
    }
    assert!(ws.handler("no.such.handler", json!({})).is_err());
    assert_eq!(ws.file("a.txt"), "one\n");
}

#[test]
fn a_message_that_is_not_json_rpc_gets_an_error_or_nothing_never_a_panic() {
    let mut ws = Ws::new("hostile-rpc", &[("a.txt", b"x")]);
    let raws = [
        "",
        "null",
        "[]",
        "7",
        "\"x\"",
        "{",
        "{}",
        "{\"jsonrpc\":\"2.0\"}",
        "{\"id\":1}",
        "{\"id\":1,\"method\":7}",
        "{\"id\":{},\"method\":\"tools/list\"}",
        "\u{0}",
        "{\"method\":\"tools/call\",\"id\":1,\"params\":7}",
    ];
    for raw in raws {
        if let Some(text) = ws.server.handle(raw) {
            let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}"));
            assert!(parsed.get("error").is_some() ^ parsed.get("result").is_some(), "{raw:?} -> {text}");
        }
    }
}

#[test]
fn a_glob_written_to_blow_up_is_answered_in_good_time() {
    let text = "a/".repeat(40) + "b";
    for pattern in [
        "**/**/**/**/**/**/**/**/**/**/x",
        "**/a/**/a/**/a/**/a/**/a/**/a/**/a/**/c",
        "*a*a*a*a*a*a*a*a*a*a*b",
        "**a**a**a**a**a**a**a**a**c",
    ] {
        let started = Instant::now();
        let _ = glob_match(pattern, &text);
        let _ = path_glob_match(pattern, &text);
        within(Duration::from_secs(1), started);
    }
}

#[test]
fn a_glob_with_odd_classes_does_not_panic_and_keeps_its_meaning() {
    for pattern in [
        "[", "[]", "[!]", "[^]", "[a-]", "[-a]", "[z-a]", "[a", "]", "[[]", "[\\]", "\u{0}", "*", "**", "?", "[a-z", "[!a-z]x", "a[", "***", "[*]",
    ] {
        for text in ["", "a", "[", "]", "/", "a/b", "\u{0}", "é", "𝒳"] {
            let _ = glob_match(pattern, text);
        }
    }
    assert!(glob_match("[a-c]x", "bx"));
    assert!(!glob_match("[a-c]x", "dx"));
    assert!(!glob_match("?", "/"));
    assert!(!glob_match("*", "a/b"));
    assert!(glob_match("**", "a/b"));
    assert!(glob_match("[!a]", "b"));
    assert!(!glob_match("[!a]", "/"));
}

#[test]
fn a_gitignore_of_two_hundred_thousand_lines_is_read() {
    let text = "*.log\n".repeat(200_000) + "\u{0}\n#\n!\n/\n\\\n";
    let started = Instant::now();
    let rules = parse_all(&text);
    assert!(rules.len() >= 200_000);
    within(Duration::from_secs(3), started);
}

#[test]
fn a_javascript_regex_that_does_not_translate_is_refused_with_a_message() {
    for js in [
        "\\",
        "a\\",
        "[a",
        "\\u",
        "\\u12",
        "\\u{",
        "\\u{12",
        "\\c",
        "\\c1",
        "(?=a)",
        "(?!a)",
        "(?<=a)",
        "(?<!a)",
        "\\1",
        "\\k<n>",
        "(?<n>a)\\k<n>",
    ] {
        // An error with a message, or a translation: never a panic.
        if let Err(why) = translate(js) {
            assert!(!why.is_empty(), "{js:?}");
        }
    }
    assert!(translate("(?=a)").unwrap_err().contains("look-ahead"));
    assert!(translate("\\1").unwrap_err().contains("back-references"));
    assert_eq!(translate("[]").unwrap(), "[^\\s\\S]");
    assert_eq!(translate("[^]").unwrap(), "[\\s\\S]");
}

#[test]
fn a_translated_regex_of_extreme_size_is_refused_by_the_engine_not_run_forever() {
    // Asserted by outcome, not by the clock: a wall-clock bound measured the runner's load as
    // much as this work (other tests run alongside), and failed on a busy CI machine.
    let build = |js: &str| {
        let rust = translate(js).unwrap_or_else(|e| panic!("{:.40} translates: {e}", js));
        regex::RegexBuilder::new(&rust).size_limit(1 << 20).build()
    };
    // Too big to compile: the engine refuses it before it runs.
    let big = "x".repeat(1_000_000);
    for js in ["(a{1000}){1000}", "(((a{100}){100}){100}){100}", "a{100000}", big.as_str()] {
        match build(js) {
            Err(regex::Error::CompiledTooBig(limit)) => assert_eq!(limit, 1 << 20),
            other => panic!("{:.40} should be refused as too big: {other:?}", js),
        }
    }
    // Catastrophic for a backtracking engine; this one has none and runs in time linear in the
    // haystack, so these compile and answer.
    let haystack = "a".repeat(10_000);
    for js in ["(a*)*b", "(a|a)*b"] {
        let re = build(js).unwrap_or_else(|e| panic!("{js} compiles: {e}"));
        assert!(!re.is_match(&haystack), "{js}");
        assert!(re.is_match(&format!("{haystack}b")), "{js}");
    }
}

#[test]
fn the_search_tool_takes_a_hostile_regex_and_query() {
    let mut ws = Ws::new("hostile-regex", &[("a.txt", b"aaaa\nbbbb\n")]);
    let long = "a".repeat(200_000);
    for query in ["(", ")", "[", "\\", "(?=a)", "(a*)*b", "(a{1000}){1000}", "\u{0}", "\u{202e}", long.as_str()] {
        let started = Instant::now();
        let _ = ws.call("search", json!({ "query": query, "regex": true }));
        within(Duration::from_secs(5), started);
    }
    let (text, err) = ws.call("search", json!({ "query": "", "regex": true }));
    assert!(err, "{text}");
}

#[test]
fn a_diff_of_huge_or_unrelated_texts_gives_up_in_good_time() {
    let a: String = (0..50_000).map(|i| format!("a{i}\n")).collect();
    let b: String = (0..50_000).map(|i| format!("b{i}\n")).collect();
    let started = Instant::now();
    assert!(textdiff::changes(&a, &b).is_none());
    within(Duration::from_secs(5), started);
    assert!(textdiff::changes("", "").unwrap().is_empty());
    assert!(textdiff::changes("a", "a").unwrap().is_empty());
    let one_line = "x".repeat(2_000_000);
    assert_eq!(textdiff::changes(&one_line, &format!("{one_line}y")).unwrap().len(), 1);
    // Offsets count UTF-16 units: the emoji is two.
    let changes = textdiff::changes("😀\nb\n", "😀\nc\n").unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].from, 3);
}
