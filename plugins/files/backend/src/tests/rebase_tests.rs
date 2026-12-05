//! The editor's stage E3 on Files' side (wiki: Code editor widget › As built: stage E3; Files
//! plugin, decisions 3 and 13): the line diff, `editor.changes`, `editor.version`, and an agent's
//! edit of a dirty file held as a proposal.

use super::Ws;
use crate::save::{Change, apply};
use crate::textdiff::changes;
use crate::workspace::version_of;
use serde_json::json;

/// `a` with `changes` applied, as the widget applies them.
fn patched(a: &str, c: &[Change]) -> String {
    apply(a, c, "\n").unwrap()
}

fn check(a: &str, b: &str) -> Vec<Change> {
    let c = changes(a, b).unwrap();
    assert_eq!(patched(a, &c), b, "{a:?} -> {b:?} by {c:?}");
    c
}

#[test]
fn the_diff_is_by_lines_and_keeps_far_apart_changes_apart() {
    assert!(check("a\nb\nc", "a\nb\nc").is_empty());
    let c = check("1\n2\n3\n4\n5\n6\n7\n", "1\nTWO\n3\n4\n5\nSIX\n7\n");
    assert_eq!(c.len(), 2);
    assert_eq!((c[0].from, c[0].to, c[0].insert.as_str()), (2, 4, "TWO\n"));
    assert_eq!((c[1].from, c[1].to, c[1].insert.as_str()), (10, 12, "SIX\n"));
    // Lines added and removed, at the ends too.
    check("a\nb\n", "x\na\nb\ny\n");
    check("a\nb\nc\n", "c\n");
    check("", "new\n");
    check("old\n", "");
    check("a\nb", "a\nb\n");
    check("x\ny\nx\ny\nx\n", "y\nx\ny\nx\ny\n");
}

#[test]
fn the_diff_counts_utf16_units() {
    // "😀" is two units: the second line starts at 3.
    let c = check("😀\nb\n", "😀\nB\n");
    assert_eq!((c[0].from, c[0].to), (3, 5));
}

#[test]
fn the_diff_holds_on_scrambled_texts() {
    // A small generator, so the cases are the same at every run.
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) % 5
    };
    for _ in 0..200 {
        let a: String = (0..next() * 3).map(|_| format!("{}\n", next())).collect();
        let b: String = (0..next() * 3).map(|_| format!("{}\n", next())).collect();
        check(&a, &b);
    }
}

#[test]
fn too_many_edits_give_up() {
    let a: String = (0..3000).map(|i| format!("a{i}\n")).collect();
    let b: String = (0..3000).map(|i| format!("b{i}\n")).collect();
    assert!(changes(&a, &b).is_none());
}

fn open(ws: &mut Ws, path: &str) -> String {
    ws.handler("editor.open", json!({ "path": path })).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn changes_since_an_opened_version() {
    let mut ws = Ws::new("changes", &[("a.txt", b"one\r\ntwo\r\nthree\r\n")]);
    let base = open(&mut ws, "a.txt");
    // Nothing changed: the same version, no change.
    assert_eq!(
        ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap(),
        json!({ "version": base, "changes": [] })
    );
    std::fs::write(ws.path("a.txt"), "one\r\n2\r\nthree\r\n").unwrap();
    let answer = ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap();
    // Against the editor's text ("\n" ends): line 2 is offsets 4 to 8.
    assert_eq!(
        answer,
        json!({ "version": version_of(b"one\r\n2\r\nthree\r\n"), "changes": [{ "from": 4, "to": 8, "insert": "2\n" }] })
    );
    // The disk's text is kept in turn: the next change is said against it.
    let next = answer["version"].as_str().unwrap().to_owned();
    std::fs::write(ws.path("a.txt"), "one\r\n2\r\nthree\r\nfour").unwrap();
    let answer = ws.handler("editor.changes", json!({ "path": "a.txt", "base": next })).unwrap();
    assert_eq!(answer["changes"], json!([{ "from": 12, "to": 12, "insert": "four" }]));
}

#[test]
fn an_unknown_base_or_a_file_grown_too_large_reloads() {
    let mut ws = Ws::new("changes-reload", &[("a.txt", b"one\n")]);
    let answer = ws.handler("editor.changes", json!({ "path": "a.txt", "base": "0123456789ab" })).unwrap();
    assert_eq!(answer, json!({ "version": version_of(b"one\n"), "reload": true }));
    // A base that is not a version is never a file name.
    let answer = ws.handler("editor.changes", json!({ "path": "a.txt", "base": "../../x" })).unwrap();
    assert_eq!(answer["reload"], true);
    let base = open(&mut ws, "a.txt");
    ws.settings(&json!({ "maxOpenMB": 1 }));
    std::fs::write(ws.path("a.txt"), "x".repeat(1024 * 1024 + 1)).unwrap();
    assert_eq!(ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap()["reload"], true);
}

#[test]
fn always_ask_answers_reload_for_any_change() {
    // `onDiskChange: ask`: no merge is offered, so the widget asks on a dirty buffer (and
    // reloads a clean one); an unchanged file still answers no change.
    let mut ws = Ws::new(
        "changes-ask",
        &[(
            "a.txt",
            b"one
two
",
        )],
    );
    let base = open(&mut ws, "a.txt");
    ws.settings(&json!({ "onDiskChange": "ask" }));
    assert_eq!(
        ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap(),
        json!({ "version": base, "changes": [] })
    );
    std::fs::write(
        ws.path("a.txt"),
        "one
2
",
    )
    .unwrap();
    let answer = ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap();
    assert_eq!(
        answer,
        json!({ "version": version_of(b"one
2
"), "reload": true })
    );
    // Back to merging: the same change is said as changes again.
    ws.settings(&json!({ "onDiskChange": "merge" }));
    let answer = ws.handler("editor.changes", json!({ "path": "a.txt", "base": base })).unwrap();
    assert_eq!(
        answer["changes"],
        json!([{ "from": 4, "to": 8, "insert": "2
" }])
    );
}

#[test]
fn a_save_keeps_its_text_as_the_next_base() {
    let mut ws = Ws::new("changes-save", &[("a.txt", b"a\nb\n")]);
    let base = open(&mut ws, "a.txt");
    let saved = ws
        .handler(
            "editor.save",
            json!({ "path": "a.txt", "base": base, "rev": 1, "changes": [{ "from": 0, "to": 1, "insert": "A" }] }),
        )
        .unwrap();
    let v = saved["version"].as_str().unwrap().to_owned();
    std::fs::write(ws.path("a.txt"), "A\nB\n").unwrap();
    let answer = ws.handler("editor.changes", json!({ "path": "a.txt", "base": v })).unwrap();
    assert_eq!(answer["changes"], json!([{ "from": 2, "to": 4, "insert": "B\n" }]));
}

#[test]
fn the_version_poll_answers_the_version_or_gone() {
    let mut ws = Ws::new("version", &[("a.txt", b"one\n")]);
    assert_eq!(
        ws.handler("editor.version", json!({ "path": "a.txt" })).unwrap(),
        json!({ "version": version_of(b"one\n") })
    );
    std::fs::write(ws.path("a.txt"), "two\n").unwrap();
    assert_eq!(
        ws.handler("editor.version", json!({ "path": "a.txt" })).unwrap()["version"],
        version_of(b"two\n")
    );
    assert_eq!(ws.handler("editor.version", json!({ "path": "gone.txt" })).unwrap(), json!({ "gone": true }));
}

/// The `view.event`s sent since the last look, as `(name, path)`.
fn events(ws: &mut Ws) -> Vec<(String, String)> {
    ws.notes()
        .into_iter()
        .filter_map(|v| {
            (v["method"] == "view.event").then(|| {
                (
                    v["params"]["name"].as_str().unwrap().to_owned(),
                    v["params"]["data"]["path"].as_str().unwrap().to_owned(),
                )
            })
        })
        .collect()
}

#[test]
fn an_edit_of_a_dirty_file_is_held_as_a_proposal() {
    let mut ws = Ws::new("proposal", &[("a.txt", b"one\ntwo\nthree\n")]);
    ws.handler("editor.dirty", json!({ "path": "a.txt", "dirty": true })).unwrap();
    let answer = ws.ok_json("edit", json!({ "path": "a.txt", "old": "two", "new": "TWO" }));
    assert_eq!(answer["pending"], true);
    assert_eq!(answer["version"], version_of(b"one\ntwo\nthree\n"));
    assert!(answer["note"].as_str().unwrap().contains("not written"));
    assert_eq!(ws.file("a.txt"), "one\ntwo\nthree\n");
    assert_eq!(events(&mut ws), [("proposal".to_owned(), "a.txt".to_owned())]);

    let listed = ws.handler("editor.proposals", json!({ "path": "a.txt" })).unwrap();
    let p = &listed["proposals"][0];
    assert_eq!(p["base"], version_of(b"one\ntwo\nthree\n"));
    assert_eq!(p["changes"], json!([{ "from": 4, "to": 8, "insert": "TWO\n" }]));
    let id = p["id"].as_str().unwrap().to_owned();

    // The compare's side: the text the edit would give, read-only.
    let opened = ws.handler("proposal.open", json!({ "id": id })).unwrap();
    assert_eq!((opened["text"].as_str(), opened["readOnly"].as_bool()), (Some("one\nTWO\nthree\n"), Some(true)));
    let part = ws
        .handler("proposal.read", json!({ "id": id, "version": opened["version"], "from": 2, "to": 3 }))
        .unwrap();
    assert_eq!(part["text"], "TWO\nthree");

    // Kept across a restart of the component (its data folder stays).
    let data = ws.data.clone();
    ws.server = papote_plugin_sdk::Server::new(crate::plugin::Files::new(crate::workspace::Workspace::new(&ws.root), &data));
    assert_eq!(ws.handler("editor.proposals", json!({ "path": "a.txt" })).unwrap()["proposals"][0]["id"], id);

    // Settled: no longer pending, still there for a compare.
    assert_eq!(
        ws.handler("editor.proposal", json!({ "id": id, "outcome": "accepted" })).unwrap(),
        json!({ "known": true })
    );
    assert_eq!(ws.handler("editor.proposals", json!({ "path": "a.txt" })).unwrap()["proposals"], json!([]));
    assert!(ws.handler("proposal.open", json!({ "id": id })).is_ok());
    assert!(ws.handler("editor.proposal", json!({ "id": id, "outcome": "maybe" })).is_err());
    assert_eq!(
        ws.handler("editor.proposal", json!({ "id": "p99", "outcome": "rejected" })).unwrap(),
        json!({ "known": false })
    );
}

#[test]
fn a_write_over_a_dirty_file_is_held_and_a_clean_one_is_written_and_told() {
    let mut ws = Ws::new("proposal-write", &[("a.txt", b"one\n")]);
    let v = ws.version("a.txt");
    ws.handler("editor.dirty", json!({ "path": "a.txt", "dirty": true })).unwrap();
    let answer = ws.ok_json("write", json!({ "path": "a.txt", "content": "uno\n", "version": v }));
    assert_eq!(answer["pending"], true);
    assert_eq!(ws.file("a.txt"), "one\n");
    events(&mut ws);
    // Clean again: the edit is written, and the view told the disk changed.
    ws.handler("editor.dirty", json!({ "path": "a.txt", "dirty": false })).unwrap();
    let answer = ws.ok_json("edit", json!({ "path": "a.txt", "old": "one", "new": "uno" }));
    assert!(answer.get("pending").is_none());
    assert_eq!(ws.file("a.txt"), "uno\n");
    assert_eq!(events(&mut ws), [("disk".to_owned(), "a.txt".to_owned())]);
    // A refused edit tells nothing.
    ws.err("edit", json!({ "path": "a.txt", "old": "nothing like it", "new": "x" }));
    assert!(events(&mut ws).is_empty());
}
