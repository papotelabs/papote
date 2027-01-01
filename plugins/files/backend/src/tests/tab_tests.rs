//! The Files tab's editing handlers (wiki: Code editor widget, the save; Files plugin › The tab)
//! and the settings Papote sends (Plugin manifest › As built in the MVP).

use super::Ws;
use crate::plugin::Files;
use crate::save::{Change, apply};
use crate::workspace::Workspace;
use crate::workspace::version_of;
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;

fn change(from: usize, to: usize, insert: &str) -> Change {
    Change {
        from,
        to,
        insert: insert.to_owned(),
    }
}

#[test]
fn changes_keep_the_endings_of_untouched_lines() {
    // The editor sees "a\nb\nc" (UTF-16 offsets); the file has CRLF.
    let text = "a\r\nb\r\nc";
    assert_eq!(apply(text, &[change(2, 3, "B")], "\r\n").unwrap(), "a\r\nB\r\nc");
    assert_eq!(apply(text, &[change(1, 1, "\nx")], "\r\n").unwrap(), "a\r\nx\r\nb\r\nc");
    assert_eq!(apply(text, &[change(0, 0, ">"), change(4, 5, "")], "\r\n").unwrap(), ">a\r\nb\r\n");
    // A mixed file: only the inserted line takes the usual ending.
    assert_eq!(apply("a\nb\r\nc", &[change(5, 5, "\nd")], "\n").unwrap(), "a\nb\r\nc\nd");
}

#[test]
fn offsets_are_utf16_units() {
    // "é" is one unit, "😀" two.
    assert_eq!(apply("é😀x", &[change(3, 4, "y")], "\n").unwrap(), "é😀y");
    assert!(apply("😀", &[change(1, 1, "y")], "\n").unwrap_err().contains("inside a character"));
    assert!(apply("ab", &[change(5, 5, "y")], "\n").unwrap_err().contains("past the end"));
}

fn open(ws: &mut Ws, path: &str) -> Value {
    ws.handler("editor.open", json!({ "path": path })).unwrap()
}

#[test]
fn a_utf8_file_opens_for_editing_and_saves_with_its_bom_and_endings() {
    let mut ws = Ws::new("save", &[("a.txt", b"\xef\xbb\xbfone\r\ntwo\r\n")]);
    let opened = open(&mut ws, "a.txt");
    assert_eq!(opened["readOnly"], false);
    assert_eq!(opened["text"], "one\ntwo\n");
    let base = opened["version"].as_str().unwrap().to_owned();
    let saved = ws
        .handler(
            "editor.save",
            json!({ "path": "a.txt", "base": base, "rev": 3, "changes": [{ "from": 4, "to": 7, "insert": "2\nthree" }] }),
        )
        .unwrap();
    let disk = std::fs::read(ws.path("a.txt")).unwrap();
    assert_eq!(disk, b"\xef\xbb\xbfone\r\n2\r\nthree\r\n");
    assert_eq!(saved, json!({ "version": version_of(&disk) }));
}

#[test]
fn a_save_over_a_file_changed_since_it_was_opened_is_a_conflict_and_writes_nothing() {
    let mut ws = Ws::new("save-conflict", &[("a.txt", b"one\n")]);
    let base = open(&mut ws, "a.txt")["version"].as_str().unwrap().to_owned();
    std::fs::write(ws.path("a.txt"), "changed by someone\n").unwrap();
    let answer = ws
        .handler("editor.save", json!({ "path": "a.txt", "base": base, "rev": 1, "changes": [] }))
        .unwrap();
    assert_eq!(answer["conflict"]["version"], version_of(b"changed by someone\n"));
    assert_eq!(ws.file("a.txt"), "changed by someone\n");
}

#[test]
fn a_save_of_a_deleted_or_grown_file_is_refused_with_a_code() {
    let mut ws = Ws::new("save-gone", &[("a.txt", b"one\n")]);
    let base = open(&mut ws, "a.txt")["version"].as_str().unwrap().to_owned();
    std::fs::remove_file(ws.path("a.txt")).unwrap();
    let gone = ws
        .handler("editor.save", json!({ "path": "a.txt", "base": base, "rev": 1, "changes": [] }))
        .unwrap();
    assert_eq!(gone["error"]["code"], "gone");
    assert!(!ws.path("a.txt").exists());
}

#[test]
fn a_deleted_file_is_written_back_as_it_was_opened_so_its_edits_save() {
    for (name, bytes) in [
        ("lf.txt", &b"one\ntwo\n"[..]),
        ("crlf.txt", b"one\r\ntwo\r\n"),
        ("bom.txt", b"\xef\xbb\xbfone\r\ntwo\r\n"),
    ] {
        let mut ws = Ws::new("recreate", &[(name, bytes)]);
        let base = open(&mut ws, name)["version"].as_str().unwrap().to_owned();
        std::fs::remove_file(ws.path(name)).unwrap();
        let back = ws.handler("editor.recreate", json!({ "path": name, "base": base })).unwrap();
        assert_eq!(back, json!({ "version": base }), "{name}");
        assert_eq!(std::fs::read(ws.path(name)).unwrap(), bytes, "{name}");
        // The editor's save of its edits now finds its base.
        let saved = ws
            .handler(
                "editor.save",
                json!({ "path": name, "base": base, "rev": 2, "changes": [{ "from": 8, "to": 8, "insert": "k\n" }] }),
            )
            .unwrap();
        assert!(saved["version"].is_string(), "{name}: {saved}");
    }
}

#[test]
fn a_recreate_never_writes_over_a_file_and_needs_the_base_kept() {
    let mut ws = Ws::new("recreate-refused", &[("a.txt", b"one\n")]);
    let base = open(&mut ws, "a.txt")["version"].as_str().unwrap().to_owned();
    // Back already (someone made it again): nothing is written, the save goes to that file.
    std::fs::write(ws.path("a.txt"), "theirs\n").unwrap();
    assert_eq!(
        ws.handler("editor.recreate", json!({ "path": "a.txt", "base": base })).unwrap(),
        json!({ "exists": true })
    );
    assert_eq!(ws.file("a.txt"), "theirs\n");
    std::fs::remove_file(ws.path("a.txt")).unwrap();
    let err = ws.handler("editor.recreate", json!({ "path": "a.txt", "base": "0123456789ab" })).unwrap_err();
    assert!(err.contains("no longer kept"), "{err}");
    assert!(!ws.path("a.txt").exists());
    assert!(ws.handler("editor.recreate", json!({ "path": ".git/x", "base": base })).is_err());
    assert!(ws.handler("editor.recreate", json!({ "path": "../a.txt", "base": base })).is_err());
}

#[test]
fn a_recreate_tells_the_shell_names_changed() {
    let mut ws = Ws::new("recreate-links", &[("a.txt", b"one\n")]);
    let base = open(&mut ws, "a.txt")["version"].as_str().unwrap().to_owned();
    std::fs::remove_file(ws.path("a.txt")).unwrap();
    let _ = ws.notes();
    ws.handler("editor.recreate", json!({ "path": "a.txt", "base": base })).unwrap();
    assert_eq!(
        ws.notes(),
        [json!({ "jsonrpc": "2.0", "method": "linksChanged", "params": { "schemes": ["file"] } })]
    );
}

#[test]
fn a_recreate_that_cannot_write_leaves_no_empty_file_behind() {
    // The name fits the disk, but the temporary file beside it does not: the write fails after
    // the name was taken.
    let name = format!("{}.txt", "c".repeat(240));
    let mut ws = Ws::new("recreate-cleanup", &[(name.as_str(), b"one\n")]);
    let base = open(&mut ws, &name)["version"].as_str().unwrap().to_owned();
    std::fs::remove_file(ws.path(&name)).unwrap();
    for _ in 0..2 {
        let err = ws.handler("editor.recreate", json!({ "path": name, "base": base })).unwrap_err();
        assert!(!err.contains("exists"), "{err}");
        assert!(!ws.path(&name).exists());
    }
}

/// A name the file had is written back even where Files would refuse it as a new name.
#[cfg(unix)]
#[test]
fn a_recreate_takes_back_a_name_a_new_file_may_not_have() {
    // Not `a:b.md`: a colon second reads as a drive letter, which no path may have.
    for name in ["aux.c", "ab:c.md"] {
        let mut ws = Ws::new("recreate-name", &[(name, b"one\n")]);
        let base = open(&mut ws, name)["version"].as_str().unwrap().to_owned();
        std::fs::remove_file(ws.path(name)).unwrap();
        let back = ws.handler("editor.recreate", json!({ "path": name, "base": base })).unwrap();
        assert_eq!(back, json!({ "version": base }), "{name}");
    }
}

#[test]
fn a_latin1_file_opens_read_only() {
    let mut ws = Ws::new("latin1", &[("a.txt", b"caf\xe9\n")]);
    let opened = open(&mut ws, "a.txt");
    assert_eq!((opened["readOnly"].clone(), opened["encoding"].clone()), (json!(true), json!("latin-1")));
}

#[test]
fn a_save_in_parts_is_written_after_the_last_part_only() {
    let mut ws = Ws::new("save-parts", &[("a.txt", b"abc")]);
    let base = open(&mut ws, "a.txt")["version"].as_str().unwrap().to_owned();
    let json = json!([{ "from": 0, "to": 1, "insert": "A" }]).to_string();
    let (p0, p1) = json.split_at(10);
    let head = |part: usize, text: &str| json!({ "path": "a.txt", "base": base, "rev": 2, "part": part, "of": 2, "text": text });
    assert_eq!(ws.handler("editor.save", head(0, p0)).unwrap(), json!({ "part": 0 }));
    assert_eq!(ws.file("a.txt"), "abc");
    assert!(ws.handler("editor.save", head(1, p1)).unwrap()["version"].is_string());
    assert_eq!(ws.file("a.txt"), "Abc");
    // A part out of order is refused, and the next save starts over.
    assert!(ws.handler("editor.save", head(1, p1)).unwrap_err().contains("out of order"));
}

#[test]
fn malformed_changes_are_refused() {
    let mut ws = Ws::new("save-bad", &[("a.txt", b"abc")]);
    let base = open(&mut ws, "a.txt")["version"].as_str().unwrap().to_owned();
    let overlap = json!([{ "from": 0, "to": 2, "insert": "" }, { "from": 1, "to": 3, "insert": "" }]);
    let err = ws
        .handler("editor.save", json!({ "path": "a.txt", "base": base, "rev": 1, "changes": overlap }))
        .unwrap_err();
    assert!(err.contains("overlap"), "{err}");
    assert_eq!(ws.file("a.txt"), "abc");
}

// --- Settings ---------------------------------------------------------------------------------

fn send(ws: &mut Ws, msg: Value) -> Option<String> {
    ws.send(&msg)
}

#[test]
fn settings_come_with_initialize_and_follow_settings_changed() {
    let mut ws = Ws::new("settings", &[("big.txt", &[b'x'; 3000]), ("a.txt", b"a")]);
    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "_meta": { "papote/settings": { "maxReadKB": 1, "maxOpenMB": 3 } } } });
    send(&mut ws, init).unwrap();
    assert_eq!(ws.server.plugin.limits.max_open_mb, 3);
    let refused = ws.err("read", json!({ "path": "big.txt" }));
    assert!(refused.contains("maxReadKB 1"), "{refused}");
    let changed = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": { "maxReadKB": 8 }, "settings": { "maxReadKB": 8, "maxOpenMB": 3 } } });
    assert!(send(&mut ws, changed).is_none());
    assert_eq!(ws.server.plugin.limits.max_read_kb, 8);
    assert!(!ws.call("read", json!({ "path": "big.txt" })).1);
    assert_eq!(ws.handler("file.info", json!({ "path": "a.txt" })).unwrap()["maxOpenMB"], 3);
}

#[test]
fn settings_are_asked_for_when_initialize_did_not_bring_them() {
    let mut ws = Ws::new("settings-get", &[("a.txt", b"a")]);
    let asked = Rc::new(Cell::new(0));
    let msg = json!({ "jsonrpc": "2.0", "id": 2, "method": "file.info", "params": { "path": "a.txt" } }).to_string();
    let counted = asked.clone();
    ws.server = Server::new(Files::new(Workspace::new(&ws.root), &ws.data)).with_settings(move || {
        counted.set(counted.get() + 1);
        Ok(r#"{ "maxOpenMB": 7 }"#.to_owned())
    });
    let answer: Value = serde_json::from_str(&ws.server.handle(&msg).unwrap()).unwrap();
    assert_eq!(answer["result"]["maxOpenMB"], 7);
    ws.server.handle(&msg).unwrap();
    assert_eq!(asked.get(), 1, "asked once");
}
