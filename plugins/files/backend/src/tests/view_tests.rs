//! The Files tab's handlers: `tree.list`, `file.info`, and the read-only editor's `editor.open`
//! and `editor.read` (the contract of `ui-code-editor`, wiki: Code editor widget).

use super::Ws;
use crate::editor;
use serde_json::{Value, json};

fn names(listing: &Value) -> Vec<String> {
    listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_owned())
        .collect()
}

fn entry<'a>(listing: &'a Value, name: &str) -> &'a Value {
    listing["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap()
}

#[test]
fn tree_lists_folders_first_and_marks_excluded_entries() {
    let mut ws = Ws::new(
        "tree-root",
        &[
            ("b.txt", b"b"),
            ("A.md", b"# a"),
            ("src/main.rs", b"fn main() {}"),
            ("node_modules/x/index.js", b""),
            ("Cargo.lock", b""),
            (".gitignore", b"*.log\nbuild/\n"),
            ("debug.log", b""),
            ("build/out.txt", b""),
            (".git/HEAD", b"ref"),
        ],
    );
    let root = ws.handler("tree.list", json!({})).unwrap();
    assert_eq!(root["path"], "");
    assert_eq!(
        names(&root),
        ["build", "node_modules", "src", ".gitignore", "A.md", "b.txt", "Cargo.lock", "debug.log"]
    );
    assert_eq!(entry(&root, "src")["dir"], true);
    assert_eq!(entry(&root, "b.txt")["size"], 1);
    assert_eq!(entry(&root, "node_modules")["excluded"], "exclude");
    assert_eq!(entry(&root, "Cargo.lock")["excluded"], "exclude");
    assert_eq!(entry(&root, "debug.log")["excluded"], "gitignore");
    assert_eq!(entry(&root, "build")["excluded"], "gitignore");
    assert!(entry(&root, "src").get("excluded").is_none());
}

#[test]
fn tree_lists_a_subfolder_with_the_gitignores_above_and_in_it() {
    let mut ws = Ws::new(
        "tree-sub",
        &[
            (".gitignore", b"*.tmp\n"),
            ("a/.gitignore", b"secret.txt\n"),
            ("a/x.tmp", b""),
            ("a/secret.txt", b""),
            ("a/ok.rs", b""),
        ],
    );
    let a = ws.handler("tree.list", json!({ "path": "a" })).unwrap();
    assert_eq!(a["path"], "a");
    assert_eq!(entry(&a, "x.tmp")["excluded"], "gitignore");
    assert_eq!(entry(&a, "secret.txt")["excluded"], "gitignore");
    assert!(entry(&a, "ok.rs").get("excluded").is_none());
}

#[test]
fn tree_ignores_gitignore_when_the_setting_is_off() {
    let mut ws = Ws::new("tree-nogit", &[(".gitignore", b"*.log\n"), ("debug.log", b"")]);
    ws.server.plugin.limits.respect_gitignore = false;
    let root = ws.handler("tree.list", json!({})).unwrap();
    assert!(entry(&root, "debug.log").get("excluded").is_none());
}

#[test]
fn tree_refuses_a_file_a_missing_folder_and_a_path_outside() {
    let mut ws = Ws::new("tree-bad", &[("f.txt", b"x")]);
    assert!(ws.handler("tree.list", json!({ "path": "f.txt" })).unwrap_err().contains("not a folder"));
    assert!(ws.handler("tree.list", json!({ "path": "nope" })).unwrap_err().contains("not found"));
    assert!(ws.handler("tree.list", json!({ "path": "../x" })).unwrap_err().contains("outside"));
    assert!(ws.handler("tree.list", json!({ "path": 3 })).unwrap_err().contains("string"));
}

#[test]
fn info_tells_text_binary_and_too_large() {
    let mut ws = Ws::new(
        "info",
        &[("a.rs", b"fn a() {}\n"), ("p.png", b"\x89PNG\r\n\x1a\n\0\0\0rest"), ("big.txt", &[b'x'; 2048])],
    );
    let a = ws.handler("file.info", json!({ "path": "a.rs" })).unwrap();
    assert_eq!(a, json!({ "path": "a.rs", "size": 10, "binary": false, "tooLarge": false, "maxOpenMB": 10 }));
    let p = ws.handler("file.info", json!({ "path": "p.png" })).unwrap();
    assert_eq!(p["binary"], true);
    assert_eq!(p["type"], "PNG image");
    assert_eq!(p["size"], 15);
    ws.server.plugin.limits.max_open_mb = 0;
    assert_eq!(ws.handler("file.info", json!({ "path": "big.txt" })).unwrap()["tooLarge"], true);
    assert_eq!(ws.handler("file.info", json!({ "path": "" })).unwrap(), json!({ "path": "", "dir": true }));
}

#[test]
fn open_answers_the_text_lines_as_the_editor_counts_them_editable() {
    let mut ws = Ws::new("open", &[("a.txt", b"one\r\ntwo\r\n"), ("e.txt", b""), ("bom.md", b"\xef\xbb\xbf# hi")]);
    let a = ws.handler("editor.open", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(a["text"], "one\ntwo\n");
    assert_eq!(a["lines"], 3);
    assert_eq!(a["eol"], "\r\n");
    assert_eq!(a["encoding"], "utf-8");
    assert_eq!(a["mode"], "buffer");
    assert_eq!(a["readOnly"], false);
    assert_eq!(a["size"], 10);
    assert_eq!(a["version"].as_str().unwrap().len(), 12);
    assert_eq!(a["version"], ws.version("a.txt"));
    let e = ws.handler("editor.open", json!({ "path": "e.txt" })).unwrap();
    assert_eq!((e["text"].as_str(), e["lines"].as_u64(), e["eol"].as_str()), (Some(""), Some(1), Some("\n")));
    let bom = ws.handler("editor.open", json!({ "path": "bom.md" })).unwrap();
    assert_eq!(bom["text"], "# hi");
}

#[test]
fn open_answers_binary_and_window_for_a_file_over_the_limit() {
    let mut ws = Ws::new("open-edge", &[("b.bin", b"a\0b"), ("big.txt", &[b'x'; 64])]);
    assert_eq!(ws.handler("editor.open", json!({ "path": "b.bin" })).unwrap(), json!({ "binary": true }));
    ws.server.plugin.limits.max_open_mb = 0;
    let big = ws.handler("editor.open", json!({ "path": "big.txt" })).unwrap();
    assert_eq!(big["mode"], "window");
    assert!(big.get("text").is_none());
}

#[test]
fn open_marks_latin1_text() {
    let mut ws = Ws::new("open-latin1", &[("l.txt", b"caf\xe9\n")]);
    let l = ws.handler("editor.open", json!({ "path": "l.txt" })).unwrap();
    assert_eq!(l["encoding"], "latin-1");
    assert_eq!(l["text"], "café\n");
}

#[test]
fn read_answers_a_part_and_refuses_a_stale_version() {
    let mut ws = Ws::new("read-part", &[("a.txt", b"l1\nl2\nl3\n")]);
    let v = ws.handler("editor.open", json!({ "path": "a.txt" })).unwrap()["version"].clone();
    let part = ws.handler("editor.read", json!({ "path": "a.txt", "version": v, "from": 2, "to": 4 })).unwrap();
    assert_eq!(part, json!({ "version": v, "from": 2, "to": 4, "text": "l2\nl3\n" }));
    let stale = ws.handler("editor.read", json!({ "path": "a.txt", "version": "000000000000", "from": 1, "to": 4 }));
    assert!(stale.unwrap_err().contains("changed"));
    assert!(ws.handler("editor.read", json!({ "path": "a.txt", "version": v, "from": 3, "to": 2 })).is_err());
}

#[test]
fn a_part_stops_at_its_byte_cap_but_holds_one_line_at_least() {
    let ws = Ws::new("read-cap", &[("a.txt", b"aaaa\nbbbb\ncccc")]);
    let path = ws.path("a.txt");
    let p = editor::read_part(&path, 1, 3, 7).unwrap();
    assert_eq!((p.to, p.text.as_str(), p.cut), (1, "aaaa", None));
    let p = editor::read_part(&path, 2, 3, 100).unwrap();
    assert_eq!((p.to, p.text.as_str()), (3, "bbbb\ncccc"));
    // A first line longer than the cap alone is held, cut, and named (review P1).
    let p = editor::read_part(&path, 3, 3, 1).unwrap();
    assert_eq!((p.to, p.text.as_str(), p.cut), (3, "c…", Some(3)));
}

#[test]
fn the_agent_tools_are_unchanged_by_the_handlers() {
    let mut ws = Ws::new("tools-same", &[("a.txt", b"x\n")]);
    let tools: Value = {
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        serde_json::from_str(&ws.send_with(&msg, super::NoRg::default()).unwrap()).unwrap()
    };
    let listed: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(listed, ["read", "search", "edit", "write", "delete"]);
    assert!(ws.handler("no.such", json!({})).unwrap_err().contains("no method"));
}
