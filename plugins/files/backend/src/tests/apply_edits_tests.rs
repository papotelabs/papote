//! `editor.applyEdits`: the edits of an extension (a rename, a code action) written to files the
//! editor does not hold open.

use super::Ws;
use serde_json::{Value, json};

fn change(from: (u64, u64), to: (u64, u64), insert: &str) -> Value {
    json!({ "from": { "line": from.0, "col": from.1 }, "to": { "line": to.0, "col": to.1 }, "insert": insert })
}

#[test]
fn edits_are_written_with_line_endings_and_utf16_columns_kept() {
    let mut ws = Ws::new(
        "apply-edits",
        &[
            ("a.txt", "one\r\ntwo \u{1F600} x\r\nthree".as_bytes()),
            ("b.txt", b"keep\n"),
            ("empty.txt", b""),
        ],
    );
    let answer = ws
        .handler(
            "editor.applyEdits",
            json!({ "edits": [
                // The emoji is two UTF-16 units: x is at column 7.
                { "path": "a.txt", "changes": [change((1, 0), (1, 3), "1"), change((2, 7), (2, 8), "y\nz"), change((3, 5), (3, 5), "!")] },
                { "path": "empty.txt", "changes": [change((1, 0), (1, 0), "new\n")] },
            ] }),
        )
        .unwrap();
    assert_eq!(answer["failed"], json!([]));
    assert_eq!(ws.file("a.txt"), "1\r\ntwo \u{1F600} y\r\nz\r\nthree!");
    assert_eq!(ws.file("empty.txt"), "new\n");
    assert_eq!(ws.file("b.txt"), "keep\n");
    let version = answer["written"][0]["version"].as_str().unwrap();
    assert_eq!(answer["written"][0]["path"], "a.txt");
    assert_eq!(version, ws.version("a.txt"));
}

#[test]
fn a_file_that_cannot_be_edited_fails_alone() {
    let mut ws = Ws::new(
        "apply-edits-fail",
        &[("a.txt", b"abc\n"), ("b.txt", b"abc\n"), (".git/config", b"x\n"), ("bin.dat", b"a\0b\n")],
    );
    let old = ws.version("a.txt");
    std::fs::write(ws.path("a.txt"), "abcd\n").unwrap();
    let ok = vec![change((1, 0), (1, 1), "X")];
    let answer = ws
        .handler(
            "editor.applyEdits",
            json!({
                "versions": { "a.txt": old },
                "edits": [
                    { "path": "a.txt", "changes": ok },
                    { "path": "b.txt", "changes": ok },
                    { "path": "../out.txt", "changes": ok },
                    { "path": ".git/config", "changes": ok },
                    { "path": "missing.txt", "changes": ok },
                    { "path": "bin.dat", "changes": ok },
                    { "path": "b.txt", "changes": ok },
                    { "path": "bad.txt", "changes": [change((9, 0), (9, 0), "x")] },
                ],
            }),
        )
        .unwrap();
    let codes: Vec<(&str, &str)> = answer["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["path"].as_str().unwrap(), f["code"].as_str().unwrap()))
        .collect();
    assert_eq!(
        codes,
        [
            ("a.txt", "changed"),
            ("../out.txt", "refused"),
            (".git/config", "refused"),
            ("missing.txt", "gone"),
            ("bin.dat", "binary"),
            ("b.txt", "invalid"),
            ("bad.txt", "gone"),
        ]
    );
    assert_eq!(ws.file("a.txt"), "abcd\n");
    assert_eq!(ws.file("b.txt"), "Xbc\n");
    assert_eq!(ws.file(".git/config"), "x\n");
    assert_eq!(answer["written"], json!([{ "path": "b.txt", "version": ws.version("b.txt") }]));
}

#[test]
fn changes_that_do_not_fit_the_text_write_nothing() {
    let mut ws = Ws::new("apply-edits-fit", &[("a.txt", b"abc\nde\n")]);
    for changes in [
        vec![change((1, 5), (1, 5), "x")],
        vec![change((3, 1), (3, 1), "x")],
        vec![change((1, 2), (1, 3), "x"), change((1, 1), (1, 2), "y")],
        vec![change((1, 2), (1, 1), "x")],
    ] {
        let answer = ws
            .handler("editor.applyEdits", json!({ "edits": [{ "path": "a.txt", "changes": changes }] }))
            .unwrap();
        assert_eq!(answer["failed"][0]["code"], "invalid", "{answer}");
        assert_eq!(ws.file("a.txt"), "abc\nde\n");
    }
    assert!(ws.handler("editor.applyEdits", json!({ "edits": "no" })).is_err());
    assert!(ws.handler("editor.applyEdits", json!({ "edits": [], "other": 1 })).is_err());
}

#[cfg(unix)]
#[test]
fn an_edit_through_a_link_is_refused() {
    let mut ws = Ws::new("apply-edits-link", &[("real/a.txt", b"abc\n")]);
    std::os::unix::fs::symlink(ws.path("real"), ws.path("link")).unwrap();
    let answer = ws
        .handler(
            "editor.applyEdits",
            json!({ "edits": [{ "path": "link/a.txt", "changes": [change((1, 0), (1, 1), "X")] }] }),
        )
        .unwrap();
    assert_eq!(answer["failed"][0]["code"], "refused");
    assert_eq!(ws.file("real/a.txt"), "abc\n");
}
