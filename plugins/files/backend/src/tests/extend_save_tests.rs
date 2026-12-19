//! The editor's extension points on Files' side, continued: contributors that change, the save
//! chain, the options and the handlers through the protocol.

use super::Ws;
use super::extend_tests::{FakeCore, result};
use crate::extend::{Extensions, transform};
use serde_json::json;

#[test]
fn a_change_of_contributors_is_noticed_on_a_full_call() {
    let core = FakeCore::default();
    let mut ext = Extensions::default();
    let p = json!({ "path": "a.rs", "version": "v", "rev": 1, "slot": "files.editor.gutter", "dirty": false });
    ext.extend(&mut core.clone(), "", &p).unwrap();
    assert!(!ext.take_contributors_changed(), "the first answer is no change");
    core.answer(
        "files.editor.gutter",
        Ok(json!({ "results": [result("demo", 0, json!({ "items": [] }))], "errors": [] })),
    );
    ext.extend(&mut core.clone(), "", &p).unwrap();
    assert!(ext.take_contributors_changed());
    ext.extend(&mut core.clone(), "", &p).unwrap();
    assert!(!ext.take_contributors_changed());
}

#[test]
fn the_save_chain_gives_the_last_text_or_stops_on_a_failure() {
    let core = FakeCore::default();
    core.answer(
        "files.save.transform",
        Ok(json!({ "steps": [], "result": { "path": "a.rs", "text": "same" }, "errors": [] })),
    );
    assert_eq!(transform(&mut core.clone(), "a.rs", "same"), Ok(None));
    assert_eq!(
        core.sent()[0],
        json!({ "slot": "files.save.transform", "args": { "path": "a.rs", "language": "rust", "text": "same" } })
    );
    let failing = FakeCore::default();
    failing.answer(
        "files.save.transform",
        Ok(json!({ "steps": [], "result": { "text": "x" }, "errors": [{ "plugin": "fmt", "contribution": "f", "code": 1, "message": "syntax error" }] })),
    );
    assert_eq!(
        transform(&mut failing.clone(), "a.rs", "x").unwrap_err(),
        "fmt failed in the save chain: syntax error"
    );
    let refused = FakeCore::default();
    refused.answer("files.save.transform", Err("not offered".into()));
    assert!(transform(&mut refused.clone(), "a.rs", "x").unwrap_err().contains("could not run"));
}

/// A save chain that upper-cases "todo".
fn upper(core: &FakeCore, text: &str) {
    core.answer(
        "files.save.transform",
        Ok(json!({ "steps": [{ "plugin": "fmt" }], "result": { "path": "a.txt", "text": text.replace("todo", "TODO") }, "errors": [] })),
    );
}

#[test]
fn a_save_writes_what_the_chain_gave_and_answers_it_as_transform() {
    let mut ws = Ws::new("save-chain", &[("a.txt", b"one\r\ntwo\r\n")]);
    let base = ws.handler("editor.open", json!({ "path": "a.txt" })).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_owned();
    let core = FakeCore::default();
    upper(&core, "one\ntodo two\n");
    ws.server.plugin.slots = Box::new(core.clone());
    let saved = ws
        .handler(
            "editor.save",
            json!({ "path": "a.txt", "base": base, "rev": 2, "changes": [{ "from": 4, "to": 4, "insert": "todo " }] }),
        )
        .unwrap();
    // Written with the file's own line endings; the transform is against the text saved.
    assert_eq!(ws.file("a.txt"), "one\r\nTODO two\r\n");
    assert_eq!(saved["transform"], json!([{ "from": 4, "to": 13, "insert": "TODO two\n" }]));
    assert_eq!(saved["version"], json!(crate::workspace::version_of(b"one\r\nTODO two\r\n")));
    assert_eq!(core.sent()[0]["args"]["text"], "one\ntodo two\n");
}

#[test]
fn a_failing_chain_saves_nothing_and_format_on_save_off_skips_it() {
    let mut ws = Ws::new("save-chain-fails", &[("a.txt", b"one\n")]);
    let base = ws.handler("editor.open", json!({ "path": "a.txt" })).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_owned();
    let core = FakeCore::default();
    core.answer(
        "files.save.transform",
        Ok(json!({ "result": {}, "errors": [{ "plugin": "fmt", "message": "boom" }] })),
    );
    ws.server.plugin.slots = Box::new(core.clone());
    let save = json!({ "path": "a.txt", "base": base, "rev": 1, "changes": [{ "from": 0, "to": 3, "insert": "two" }] });
    let refused = ws.handler("editor.save", save.clone()).unwrap();
    assert_eq!(refused["error"]["code"], "transform");
    assert!(refused["error"]["message"].as_str().unwrap().contains("fmt failed in the save chain: boom"));
    assert_eq!(ws.file("a.txt"), "one\n");
    ws.settings(&json!({ "formatOnSave": false }));
    assert!(ws.handler("editor.save", save).unwrap().get("transform").is_none());
    assert_eq!(ws.file("a.txt"), "two\n");
    assert_eq!(core.sent().len(), 1);
}

#[test]
fn options_come_from_the_settings_and_a_change_is_told_the_view() {
    let mut ws = Ws::new("editor-options", &[]);
    let defaults = json!({ "liveDebounceMs": 300, "liveMaxKB": 1024, "inlayHints": true, "autoSave": "off", "autoSaveDelayMs": 1000, "onDiskChange": "merge" });
    assert_eq!(ws.handler("editor.options", json!({})).unwrap(), defaults);
    ws.notes();
    ws.settings(&json!({ "liveDebounceMs": 500 }));
    let note = ws.notes().remove(0);
    assert_eq!(
        note["params"],
        json!({ "name": "options", "data": { "liveDebounceMs": 500, "liveMaxKB": 1024, "inlayHints": true, "autoSave": "off", "autoSaveDelayMs": 1000, "onDiskChange": "merge" } })
    );
    ws.settings(&json!({ "liveDebounceMs": 500, "inlayHints": false }));
    let note = ws.notes().remove(0);
    assert_eq!(note["params"]["data"]["inlayHints"], false);
    ws.settings(&json!({ "liveDebounceMs": 500, "inlayHints": true }));
    assert_eq!(ws.notes().remove(0)["params"]["data"]["inlayHints"], true);
    // Auto save is the view's: a change of it is told the view too.
    ws.settings(&json!({ "liveDebounceMs": 500, "autoSave": "afterDelay", "autoSaveDelayMs": 400 }));
    let note = ws.notes().remove(0);
    assert_eq!(
        note["params"]["data"],
        json!({ "liveDebounceMs": 500, "liveMaxKB": 1024, "inlayHints": true, "autoSave": "afterDelay", "autoSaveDelayMs": 400, "onDiskChange": "merge" })
    );
    ws.settings(&json!({ "liveDebounceMs": 500, "autoSave": "afterDelay", "autoSaveDelayMs": 400, "onDiskChange": "ask" }));
    assert_eq!(ws.notes().remove(0)["params"]["data"]["onDiskChange"], "ask");
    ws.settings(&json!({ "exclude": ["x"] }));
    assert!(ws.notes().is_empty());
}

#[test]
fn rename_and_actions_pass_their_arguments_and_relay_partial() {
    let mut ws = Ws::new("extend-edits", &[]);
    let core = FakeCore::default();
    ws.server.plugin.slots = Box::new(core.clone());
    core.answer(
        "files.editor.rename",
        Ok(json!({ "results": [result("demo", 0, json!({ "items": [], "partial": true }))], "errors": [] })),
    );
    let p =
        json!({ "path": "a.rs", "version": "v", "rev": 1, "slot": "files.editor.rename", "dirty": false, "position": { "line": 2, "col": 3 }, "newName": "b" });
    let answer = ws.handler("editor.extend", p).unwrap();
    assert_eq!(answer["results"][0]["partial"], true);
    let sent = core.sent().remove(0);
    assert_eq!(sent["args"]["newName"], "b");
    assert_eq!(sent["args"]["position"], json!({ "line": 2, "col": 3 }));
    let range = json!({ "from": { "line": 1, "col": 0 }, "to": { "line": 1, "col": 4 } });
    let p = json!({ "path": "a.rs", "version": "v", "rev": 1, "slot": "files.editor.actions", "dirty": false, "range": range, "only": "quickfix" });
    ws.handler("editor.extend", p.clone()).unwrap();
    let sent = core.sent().remove(1);
    assert_eq!(sent["args"]["range"], range);
    assert_eq!(sent["args"]["only"], "quickfix");
    let mut bad = p.clone();
    bad["only"] = json!("everything");
    assert!(ws.handler("editor.extend", bad).is_err());
    let mut bad = p;
    bad["range"] = json!({ "from": { "line": 0, "col": 0 }, "to": { "line": 1, "col": 0 } });
    assert!(ws.handler("editor.extend", bad).is_err());
}

#[test]
fn the_handlers_answer_through_the_protocol_and_tell_the_view_of_new_contributors() {
    let mut ws = Ws::new("extend-rpc", &[]);
    let core = FakeCore::default();
    ws.server.plugin.slots = Box::new(core.clone());
    let p = json!({ "path": "a.rs", "version": "v", "rev": 1, "slot": "files.editor.gutter", "dirty": false });
    assert_eq!(ws.handler("editor.extend", p.clone()).unwrap(), json!({ "results": [] }));
    core.answer(
        "files.editor.gutter",
        Ok(json!({ "results": [result("demo", 0, json!({ "items": [] }))], "errors": [] })),
    );
    ws.handler("editor.extend", p).unwrap();
    let note = ws.notes().remove(0);
    assert_eq!(note["params"]["name"], "contributors");
    let live = json!({ "path": "a.rs", "base": "v", "rev": 2, "slots": ["files.editor.gutter"], "since": 1, "changes": [] });
    assert_eq!(ws.handler("editor.live", live).unwrap()["resync"], true);
}
