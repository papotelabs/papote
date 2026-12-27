//! A line over [`PART_BYTES`], which `editor.read` cuts (wiki: Code editor widget › The document):
//! the file opens read-only with the reason, is never merged into a buffer, and no save is written
//! against it or gives one.

use super::Ws;
use super::extend_tests::FakeCore;
use crate::editor::{PART_BYTES, editor_text, long_line, long_line_in};
use serde_json::{Value, json};

/// `before`, a line of `len` bytes of `x`, `after`.
fn with_line(before: &str, len: usize, after: &str) -> Vec<u8> {
    format!("{before}{}{after}", "x".repeat(len)).into_bytes()
}

fn open(ws: &mut Ws, path: &str) -> Value {
    ws.handler("editor.open", json!({ "path": path })).unwrap()
}

fn read(ws: &mut Ws, path: &str, version: &Value, line: usize) -> Value {
    ws.handler("editor.read", json!({ "path": path, "version": version, "from": line, "to": line }))
        .unwrap()
}

fn save(ws: &mut Ws, path: &str, base: &Value, changes: Value) -> Value {
    ws.handler("editor.save", json!({ "path": path, "base": base, "rev": 1, "changes": changes }))
        .unwrap()
}

#[test]
fn a_file_with_a_line_over_a_part_opens_read_only_and_says_why() {
    let long = with_line("first\r\n", PART_BYTES + 1, "\r\nlast\r\n");
    let mut ws = Ws::new(
        "long-open",
        &[
            ("long.js", &long),
            ("edge.js", &with_line("first\n", PART_BYTES, "\nlast\n")),
            ("small.txt", b"one\ntwo\n"),
        ],
    );
    let o = open(&mut ws, "long.js");
    assert_eq!((&o["readOnly"], &o["readOnlyReason"]), (&json!(true), &json!("long-line")));
    assert_eq!((&o["mode"], &o["encoding"], o.get("text")), (&json!("buffer"), &json!("utf-8"), None));
    // It is the line `read` cuts.
    assert_eq!(read(&mut ws, "long.js", &o["version"], 2)["cut"], 2);
    // A line of exactly a part is whole in the editor: the file is edited as any other.
    let o = open(&mut ws, "edge.js");
    assert_eq!((&o["readOnly"], o.get("readOnlyReason"), o.get("text")), (&json!(false), None, None));
    let part = read(&mut ws, "edge.js", &o["version"], 2);
    assert_eq!((part["text"].as_str().unwrap().len(), part.get("cut")), (PART_BYTES, None));
    // A small file, sent inline, has no reason.
    let o = open(&mut ws, "small.txt");
    assert_eq!(
        (&o["readOnly"], o.get("readOnlyReason"), &o["text"]),
        (&json!(false), None, &json!("one\ntwo\n"))
    );
}

#[test]
fn the_cap_counts_the_bytes_of_the_text_at_a_character_boundary() {
    // "€" is three bytes: one `x` then 349,525 of them is a part exactly, one more `x` is over.
    let euros = "€".repeat(PART_BYTES / 3);
    let (fits, over) = (format!("x{euros}\n"), format!("a\nxx{euros}"));
    // With a BOM, which the text leaves out, and a cut that falls inside a character.
    let bom = format!("\u{feff}{euros}€\r\nend");
    let mut ws = Ws::new(
        "long-chars",
        &[("fits.txt", fits.as_bytes()), ("over.txt", over.as_bytes()), ("bom.txt", bom.as_bytes())],
    );
    let o = open(&mut ws, "fits.txt");
    assert_eq!((&o["readOnly"], o.get("readOnlyReason")), (&json!(false), None));
    assert_eq!(read(&mut ws, "fits.txt", &o["version"], 1).get("cut"), None);
    for (path, line) in [("over.txt", 2), ("bom.txt", 1)] {
        let o = open(&mut ws, path);
        assert_eq!((&o["readOnly"], &o["readOnlyReason"]), (&json!(true), &json!("long-line")), "{path}");
        let part = read(&mut ws, path, &o["version"], line);
        let text = part["text"].as_str().unwrap();
        assert_eq!(part["cut"], line, "{path}");
        assert!(text.ends_with("€…") && text.len() <= PART_BYTES + "…".len(), "{path}: {}", text.len());
    }
}

#[test]
fn a_latin1_file_stays_read_only_for_its_encoding_and_a_long_line_is_told_by_its_text() {
    // Read as Latin-1, each of these bytes is two of text: 600 KiB of file is a line over 1 MiB.
    let mut ws = Ws::new("long-latin1", &[("l.txt", b"caf\xe9\n"), ("big.txt", &vec![0xe9; 600 * 1024])]);
    let l = open(&mut ws, "l.txt");
    assert_eq!(
        (&l["readOnly"], &l["encoding"], l.get("readOnlyReason")),
        (&json!(true), &json!("latin-1"), None)
    );
    let big = open(&mut ws, "big.txt");
    assert_eq!(
        (&big["readOnly"], &big["encoding"], &big["readOnlyReason"]),
        (&json!(true), &json!("latin-1"), &json!("long-line"))
    );
    assert_eq!(read(&mut ws, "big.txt", &big["version"], 1)["cut"], 1);
}

#[test]
fn the_long_line_of_a_file_is_the_one_of_its_text() {
    let x = |n: usize| "x".repeat(n);
    let cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"a\r\nb\n".to_vec(),
        x(PART_BYTES).into_bytes(),
        format!("\u{feff}{}\r\n", x(PART_BYTES)).into_bytes(),
        format!("\u{feff}{}\r\n", x(PART_BYTES + 1)).into_bytes(),
        format!("a\n\n{}\r", x(PART_BYTES)).into_bytes(),
        format!("a\n\n{}\nb", x(PART_BYTES + 1)).into_bytes(),
        [b"a\n".to_vec(), vec![0xe9; PART_BYTES / 2], b"\n".to_vec()].concat(),
        [b"a\n".to_vec(), vec![0xe9; PART_BYTES / 2 + 1], b"\n".to_vec()].concat(),
    ];
    let found: Vec<Option<usize>> = cases.iter().map(|bytes| long_line(bytes)).collect();
    assert_eq!(found, [None, None, None, None, Some(1), None, Some(3), None, Some(2)]);
    for (bytes, line) in cases.iter().zip(found) {
        assert_eq!(long_line_in(&editor_text(bytes)), line);
    }
}

#[test]
fn a_save_against_a_file_with_a_long_line_is_refused_and_writes_nothing() {
    let long = with_line("\u{feff}first\r\n", PART_BYTES + 1, "\r\nlast\r\n");
    let mut ws = Ws::new("long-save", &[("long.js", &long)]);
    let base = open(&mut ws, "long.js")["version"].clone();
    // What a shell that edits the cut text would send: offsets in a text shorter than the file.
    let refused = save(
        &mut ws,
        "long.js",
        &base,
        json!([{ "from": PART_BYTES + 8, "to": PART_BYTES + 12, "insert": "LAST" }]),
    );
    assert_eq!(refused["error"]["code"], "long-line");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("line 2 of long.js is over 1 MB") && message.ends_with("Your text is kept, not saved"),
        "{message}"
    );
    assert!(std::fs::read(ws.path("long.js")).unwrap() == long, "the file was written");
    // No change at all is refused the same way: nothing is ever written over such a file.
    assert_eq!(save(&mut ws, "long.js", &base, json!([]))["error"]["code"], "long-line");
    assert!(std::fs::read(ws.path("long.js")).unwrap() == long, "the file was written");
}

#[test]
fn a_save_that_would_give_a_long_line_is_refused_so_the_next_save_never_is() {
    let mut ws = Ws::new("long-result", &[("a.txt", b"one\r\ntwo\r\n")]);
    let base = open(&mut ws, "a.txt")["version"].clone();
    let paste = |len: usize| json!([{ "from": 4, "to": 7, "insert": "x".repeat(len) }]);
    let refused = save(&mut ws, "a.txt", &base, paste(PART_BYTES + 1));
    assert_eq!(refused["error"]["code"], "long-line");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("line 2 is over 1 MB") && message.contains("break it into shorter lines"),
        "{message}"
    );
    assert_eq!(ws.file("a.txt"), "one\r\ntwo\r\n");
    // A line of exactly a part is saved, and the file it gives is still one to edit and save.
    let saved = save(&mut ws, "a.txt", &base, paste(PART_BYTES));
    assert_eq!(ws.file("a.txt").len(), "one\r\n\r\n".len() + PART_BYTES);
    let again = open(&mut ws, "a.txt");
    assert_eq!(
        (&again["version"], &again["readOnly"], again.get("readOnlyReason")),
        (&saved["version"], &json!(false), None)
    );
    let next = save(&mut ws, "a.txt", &saved["version"], json!([{ "from": 0, "to": 3, "insert": "1" }]));
    assert!(next["version"].is_string(), "{next}");
    assert!(ws.file("a.txt").starts_with("1\r\nxxx"));
}

#[test]
fn a_save_chain_that_gives_a_long_line_saves_nothing() {
    let mut ws = Ws::new("long-chain", &[("a.txt", b"one\ntwo\n")]);
    let base = open(&mut ws, "a.txt")["version"].clone();
    let core = FakeCore::default();
    let minified = format!("one\n{}\n", "x".repeat(PART_BYTES + 1));
    core.answer(
        "files.save.transform",
        Ok(json!({ "steps": [{ "plugin": "min" }], "result": { "path": "a.txt", "text": minified }, "errors": [] })),
    );
    ws.server.plugin.slots = Box::new(core.clone());
    let refused = save(&mut ws, "a.txt", &base, json!([{ "from": 0, "to": 0, "insert": "" }]));
    assert_eq!(refused["error"]["code"], "long-line");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("the save chain made line 2 longer than 1 MB") && message.contains("a.txt was not saved"),
        "{message}"
    );
    assert_eq!(ws.file("a.txt"), "one\ntwo\n");
}

#[test]
fn changes_from_or_to_a_text_with_a_long_line_answer_reload() {
    let long = with_line("first\n", PART_BYTES + 1, "\nlast\n");
    let mut ws = Ws::new("long-changes", &[("long.js", &long), ("a.txt", b"one\ntwo\n")]);
    // The editor holds the long file cut: what changed on disk is not told as offsets in its text.
    let base = open(&mut ws, "long.js")["version"].clone();
    std::fs::write(ws.path("long.js"), with_line("FIRST\n", PART_BYTES + 1, "\nlast\n")).unwrap();
    let c = ws.handler("editor.changes", json!({ "path": "long.js", "base": base })).unwrap();
    assert_eq!((&c["reload"], c.get("changes")), (&json!(true), None));
    // It lost its long line: still a reload, since the base is the cut one.
    std::fs::write(ws.path("long.js"), "first\nshort\nlast\n").unwrap();
    let c = ws.handler("editor.changes", json!({ "path": "long.js", "base": base })).unwrap();
    assert_eq!(c["reload"], true);
    // A file the editor holds whole that gets a long line on disk is opened again (read-only).
    let base = open(&mut ws, "a.txt")["version"].clone();
    std::fs::write(ws.path("a.txt"), "one\nTWO\n").unwrap();
    let merged = ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap();
    assert_eq!(merged["changes"], json!([{ "from": 4, "to": 8, "insert": "TWO\n" }]));
    std::fs::write(ws.path("a.txt"), with_line("one\n", PART_BYTES + 1, "\n")).unwrap();
    let c = ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap();
    assert_eq!((&c["reload"], c.get("changes")), (&json!(true), None));
}
