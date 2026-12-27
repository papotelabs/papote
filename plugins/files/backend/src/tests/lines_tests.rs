//! A file's lines are walked, never listed ([`Doc::lines`]): an edit by lines and
//! `editor.applyEdits` on a file of nothing but line breaks (as many lines as bytes), and the
//! endings, the BOM and the messages an edit by lines keeps.

use super::Ws;
use crate::doc::Doc;
use serde_json::{Value, json};

/// Lines in the dense file: a list of them, at 16 bytes or more each, is what must not be built.
const DENSE: usize = 1_000_000;

/// Replaces `lines` of `path` by `new`, with the version of a read.
fn edit(ws: &mut Ws, path: &str, lines: &str, new: &str) -> Value {
    let version = ws.version(path);
    ws.ok_json("edit", json!({ "path": path, "lines": lines, "new": new, "version": version }))
}

fn edit_err(ws: &mut Ws, path: &str, lines: &str) -> String {
    let version = ws.version(path);
    ws.err("edit", json!({ "path": path, "lines": lines, "new": "x", "version": version }))
}

#[test]
fn the_lines_of_a_text_come_one_at_a_time_each_with_its_ending() {
    let lines = |text: &str| -> Vec<(String, String)> {
        let doc = Doc {
            bom: false,
            text: text.to_owned(),
        };
        doc.lines().map(|(body, end)| (body.to_owned(), end.to_owned())).collect()
    };
    let pair = |body: &str, end: &str| (body.to_owned(), end.to_owned());
    assert!(lines("").is_empty());
    assert_eq!(lines("a"), [pair("a", "")]);
    assert_eq!(lines("\n"), [pair("", "\n")]);
    assert_eq!(
        lines("a\r\n\nb\r\r\nc"),
        [pair("a", "\r\n"), pair("", "\n"), pair("b\r", "\r\n"), pair("c", "")]
    );
    // Nothing is read ahead: the first lines of a dense text cost only themselves.
    let dense = Doc {
        bom: false,
        text: "\n".repeat(DENSE),
    };
    assert_eq!(dense.lines().take(2).collect::<Vec<_>>(), [("", "\n"), ("", "\n")]);
    assert_eq!(dense.lines().count(), DENSE);
}

#[test]
fn an_edit_by_lines_of_a_dense_file_changes_only_the_lines_named() {
    let mut ws = Ws::new("lines-dense", &[("dense.txt", "\n".repeat(DENSE).as_bytes())]);
    let v = edit(&mut ws, "dense.txt", "1", "first");
    assert_eq!(
        (&v["replaced"], &v["now"], &v["added"], &v["removed"]),
        (&json!("1"), &json!("1"), &json!(1), &json!(1))
    );
    let last = DENSE.to_string();
    let v = edit(&mut ws, "dense.txt", &last, "last\nand more");
    assert_eq!(
        (&v["replaced"], &v["now"], &v["added"]),
        (&json!(last), &json!(format!("{DENSE}-{}", DENSE + 1)), &json!(2))
    );
    let v = edit(&mut ws, "dense.txt", "3-5", "");
    assert_eq!((&v["now"], &v["removed"]), (&Value::Null, &json!(3)));
    let text = ws.file("dense.txt");
    assert!(
        text.starts_with("first\n\n\n") && text.ends_with("\n\nlast\nand more\n"),
        "{} bytes",
        text.len()
    );
    assert_eq!(text.len(), DENSE - 5 + "first\n".len() + "last\nand more\n".len());
    // The count of the refusal is the file's, walked to its end.
    let err = edit_err(&mut ws, "dense.txt", &format!("{}", DENSE + 5));
    assert_eq!(err, format!("range outside the file: it has {} lines; nothing was changed", DENSE - 2));
    assert_eq!(ws.file("dense.txt").len(), text.len());
}

#[test]
fn an_edit_by_lines_keeps_the_bom_the_endings_and_the_last_lines_rule() {
    let src = "\u{feff}one\r\ntwo\r\nthree\nfour";
    let mut ws = Ws::new("lines-eol", &[("w.txt", src.as_bytes()), ("lf.txt", b"a\nb\r\nc\n")]);
    // The first line, after the BOM; the new text's own ending is not added to a line that has one.
    edit(&mut ws, "w.txt", "1", "1\n");
    assert_eq!(ws.file("w.txt"), "\u{feff}1\r\ntwo\r\nthree\nfour");
    // A line keeps its own ending, whatever the file's usual one.
    edit(&mut ws, "w.txt", "3", "3\n3b");
    assert_eq!(ws.file("w.txt"), "\u{feff}1\r\ntwo\r\n3\r\n3b\nfour");
    // The last line has no ending: it takes one only when the new text ends with one.
    edit(&mut ws, "w.txt", "5", "5");
    assert_eq!(ws.file("w.txt"), "\u{feff}1\r\ntwo\r\n3\r\n3b\n5");
    edit(&mut ws, "w.txt", "5", "five\n");
    assert_eq!(ws.file("w.txt"), "\u{feff}1\r\ntwo\r\n3\r\n3b\nfive\r\n");
    // Lines removed go with their endings; the whole range, to the last line.
    edit(&mut ws, "w.txt", "2-3", "");
    assert_eq!(ws.file("w.txt"), "\u{feff}1\r\n3b\nfive\r\n");
    edit(&mut ws, "w.txt", "1-3", "all");
    assert_eq!(ws.file("w.txt"), "\u{feff}all\r\n");
    // An LF file: a CRLF line in it stays CRLF, the others LF.
    edit(&mut ws, "lf.txt", "2", "B");
    assert_eq!(ws.file("lf.txt"), "a\nB\r\nc\n");
    edit(&mut ws, "lf.txt", "1", "A\r\nA2");
    assert_eq!(ws.file("lf.txt"), "A\nA2\nB\r\nc\n");
}

#[test]
fn an_edit_by_lines_outside_the_file_says_how_many_lines_it_has() {
    let mut ws = Ws::new("lines-range", &[("w.txt", b"one\r\ntwo\r\nthree"), ("end.txt", b"one\n"), ("e.txt", b"")]);
    for (path, lines, count) in [
        ("w.txt", "4", 3),
        ("w.txt", "2-4", 3),
        ("end.txt", "2", 1),
        ("end.txt", "1-2", 1),
        ("e.txt", "1", 0),
    ] {
        let err = edit_err(&mut ws, path, lines);
        assert_eq!(
            err,
            format!("range outside the file: it has {count} lines; nothing was changed"),
            "{path} {lines}"
        );
    }
    assert_eq!(
        (ws.file("w.txt"), ws.file("end.txt"), ws.file("e.txt")),
        ("one\r\ntwo\r\nthree".to_owned(), "one\n".to_owned(), String::new())
    );
}

fn at(line: usize, col: usize, insert: &str) -> Value {
    json!({ "from": { "line": line, "col": col }, "to": { "line": line, "col": col }, "insert": insert })
}

#[test]
fn edits_by_position_reach_the_first_and_last_lines_of_a_dense_file() {
    let mut ws = Ws::new(
        "lines-positions",
        &[("dense.txt", "\n".repeat(DENSE).as_bytes()), ("crlf.txt", "é\r\n\u{1F600}b".as_bytes())],
    );
    let mut apply = |path: &str, changes: Vec<Value>| {
        ws.handler("editor.applyEdits", json!({ "edits": [{ "path": path, "changes": changes }] }))
            .unwrap()
    };
    // The empty line after the last line break is line DENSE + 1.
    let done = apply("dense.txt", vec![at(1, 0, "first"), at(DENSE / 2, 0, "middle"), at(DENSE + 1, 0, "last")]);
    assert_eq!(done["failed"], json!([]));
    for (line, col, why) in [
        (DENSE + 2, 0, "line 1000002 is past the end of the file"),
        (2, 1, "col 1 is past the end of line 2"),
    ] {
        let failed = apply("dense.txt", vec![at(1, 0, "x"), at(line, col, "x")]);
        assert_eq!(failed["failed"][0]["code"], "invalid");
        assert!(failed["failed"][0]["message"].as_str().unwrap().contains(why), "{failed}");
    }
    // Columns are UTF-16 units, and a CRLF is one place: the last line has no line after it.
    let done = apply("crlf.txt", vec![at(1, 1, "!"), at(2, 2, "a"), at(2, 3, "c")]);
    assert_eq!(done["failed"], json!([]));
    let failed = apply("crlf.txt", vec![at(3, 0, "x")]);
    assert!(
        failed["failed"][0]["message"].as_str().unwrap().contains("line 3 is past the end of the file"),
        "{failed}"
    );
    let text = ws.file("dense.txt");
    assert!(text.starts_with("first\n\n") && text.ends_with("\n\nlast"), "{} bytes", text.len());
    assert_eq!(text.find("middle"), Some("first".len() + DENSE / 2 - 1));
    assert_eq!(ws.file("crlf.txt"), "é!\r\n\u{1F600}abc");
}
