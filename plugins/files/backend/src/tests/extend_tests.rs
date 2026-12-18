//! The editor's extension points and the save chain on Files' side (wiki: Code editor widget ›
//! As built: stage E4): `editor.extend`, `editor.live`, `editor.options` and `editor.save`
//! through a fake core's `slot.call`.

use super::Ws;
use crate::extend::{Extensions, START_WITHIN, Slots, language_of, transform};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// One slot's canned answer.
type Canned = (String, Result<Value, String>);

/// A core with canned answers per slot, keeping the params it was sent; each call takes `cost`
/// on the shared clock.
#[derive(Clone, Default)]
struct FakeCore {
    sent: Rc<RefCell<Vec<Value>>>,
    answers: Rc<RefCell<Vec<Canned>>>,
    clock: Rc<Cell<Duration>>,
    cost: Duration,
}

impl FakeCore {
    fn answer(&self, slot: &str, answer: Result<Value, String>) {
        self.answers.borrow_mut().push((slot.to_owned(), answer));
    }
    fn sent(&self) -> Vec<Value> {
        self.sent.borrow().clone()
    }
}

impl Slots for FakeCore {
    fn call(&mut self, params: &Value) -> Result<Value, String> {
        self.sent.borrow_mut().push(params.clone());
        self.clock.set(self.clock.get() + self.cost);
        let slot = params["slot"].as_str().unwrap();
        let found = self.answers.borrow().iter().find(|(s, _)| s == slot).map(|(_, a)| a.clone());
        found.unwrap_or_else(|| Ok(json!({ "results": [], "errors": [] })))
    }
}

fn result(plugin: &str, priority: i64, answer: Value) -> Value {
    json!({ "plugin": plugin, "contribution": "marks", "priority": priority, "result": answer })
}

fn diag(line: u64) -> Value {
    json!({ "from": { "line": line, "col": 0 }, "to": { "line": line, "col": 4 }, "severity": "info", "message": "TODO" })
}

#[test]
fn languages_follow_the_widgets_guess() {
    assert_eq!(language_of("src/main.rs"), "rust");
    assert_eq!(language_of("a/b.TSX"), "typescript");
    assert_eq!(language_of("Cargo.lock"), "toml");
    assert_eq!(language_of(".gitignore"), "text");
    assert_eq!(language_of("README"), "text");
    assert_eq!(language_of("notes.md"), "markdown");
}

#[test]
fn extend_relays_one_slots_contributors_about_the_saved_text() {
    let core = FakeCore::default();
    core.answer(
        "files.editor.diagnostics",
        Ok(json!({
            "results": [result("demo", 5, json!({ "items": [diag(2)] })), result("bad", 1, json!({ "nope": 1 }))],
            "errors": [{ "plugin": "slow", "contribution": "x", "code": -32005, "message": "timed out" }],
        })),
    );
    let mut ext = Extensions::default();
    let params = json!({ "path": "src/a.rs", "version": "v1", "rev": 3, "slot": "files.editor.diagnostics", "dirty": true });
    let answer = ext.extend(&mut core.clone(), "", &params).unwrap();
    // A pushed slot asks every contributor about the saved text, dirty or not.
    assert_eq!(
        core.sent(),
        [json!({ "slot": "files.editor.diagnostics", "args": { "path": "src/a.rs", "language": "rust", "rev": 3, "version": "v1" } })]
    );
    // The answer without items is left out; the failure is only logged.
    assert_eq!(
        answer,
        json!({ "results": [{ "slot": "files.editor.diagnostics", "plugin": "demo", "contribution": "marks", "priority": 5, "items": [diag(2)] }] })
    );
}

#[test]
fn extend_refuses_a_slot_files_does_not_offer_and_bad_params() {
    let mut ext = Extensions::default();
    let mut core = FakeCore::default();
    let base = json!({ "path": "a.rs", "version": "v", "rev": 1, "dirty": false });
    let mut p = base.clone();
    p["slot"] = json!("files.editor.nothing");
    assert!(ext.extend(&mut core, "", &p).unwrap_err().contains("not a slot Files offers"));
    p["slot"] = json!("files.save.transform");
    assert!(ext.extend(&mut core, "", &p).is_err());
    p["slot"] = json!("files.editor.hover");
    p["position"] = json!({ "line": 0, "col": 1 });
    assert!(ext.extend(&mut core, "", &p).unwrap_err().contains("position"));
    p["position"] = json!({ "line": 1, "col": 1 });
    p["extra"] = json!(1);
    assert!(ext.extend(&mut core, "", &p).is_err());
    assert!(core.sent().is_empty());
}

#[test]
fn a_refused_slot_call_is_the_handlers_error() {
    let core = FakeCore::default();
    core.answer("files.editor.lens", Err("only the plugin that offers a slot calls it".into()));
    let p = json!({ "path": "a.rs", "version": "v", "rev": 1, "slot": "files.editor.lens", "dirty": false });
    let err = Extensions::default().extend(&mut core.clone(), "", &p).unwrap_err();
    assert!(err.starts_with("files.editor.lens: only the plugin"), "{err}");
}

#[test]
fn hover_in_a_dirty_buffer_asks_the_live_contributors_with_the_text_at_rev() {
    let core = FakeCore::default();
    let mut ext = Extensions::default();
    let live = json!({ "path": "a.rs", "base": "v", "rev": 4, "slots": [], "text": "fn main() {}\n" });
    ext.live(&mut core.clone(), "", &live, &|| Duration::ZERO).unwrap();
    let hover = json!({ "path": "a.rs", "version": "v", "rev": 4, "slot": "files.editor.hover", "dirty": true, "position": { "line": 1, "col": 3 } });
    ext.extend(&mut core.clone(), "", &hover).unwrap();
    assert_eq!(
        core.sent(),
        [json!({ "slot": "files.editor.hover", "live": true, "args": {
            "path": "a.rs", "language": "rust", "rev": 4, "position": { "line": 1, "col": 3 }, "base": "v", "text": "fn main() {}\n",
        } })]
    );
    // At a rev Files has no text for, nothing is asked: a saved-text answer would be misplaced.
    let mut later = hover.clone();
    later["rev"] = json!(5);
    assert_eq!(ext.extend(&mut core.clone(), "", &later).unwrap(), json!({ "results": [] }));
    assert_eq!(core.sent().len(), 1);
    // Clean: the saved text, every contributor.
    let mut clean = hover;
    clean["dirty"] = json!(false);
    ext.extend(&mut core.clone(), "", &clean).unwrap();
    assert_eq!(core.sent()[1]["args"]["version"], "v");
    assert!(core.sent()[1].get("live").is_none());
}

#[test]
fn a_worktrees_live_text_is_not_the_main_checkouts_of_the_same_path() {
    let core = FakeCore::default();
    let mut ext = Extensions::default();
    let live = json!({ "path": "a.rs", "base": "v", "rev": 4, "slots": [], "text": "worktree\n" });
    ext.live(&mut core.clone(), ".papote/work/fix", &live, &|| Duration::ZERO).unwrap();
    let hover = json!({ "path": "a.rs", "version": "v", "rev": 4, "slot": "files.editor.hover", "dirty": true, "position": { "line": 1, "col": 1 } });
    // The main checkout's a.rs at the same rev has no text kept: nothing is asked.
    assert_eq!(ext.extend(&mut core.clone(), "", &hover).unwrap(), json!({ "results": [] }));
    assert!(core.sent().is_empty());
    // Changes from the main checkout do not apply to the worktree's text: it asks for its own.
    let changes = json!({ "path": "a.rs", "base": "v", "rev": 5, "slots": [], "since": 4, "changes": [] });
    assert_eq!(ext.live(&mut core.clone(), "", &changes, &|| Duration::ZERO).unwrap()["resync"], true);
    ext.extend(&mut core.clone(), ".papote/work/fix", &hover).unwrap();
    assert_eq!(core.sent()[0]["args"]["text"], "worktree\n");
}

#[test]
fn completion_and_signature_pass_the_trigger_and_relay_incomplete_and_active_signature() {
    let core = FakeCore::default();
    core.answer(
        "files.editor.completion",
        Ok(json!({ "results": [result("ls", 1, json!({ "items": [{ "label": "x" }], "rev": 2, "incomplete": true }))], "errors": [] })),
    );
    core.answer(
        "files.editor.signature",
        Ok(json!({ "results": [result("ls", 1, json!({ "items": [{ "label": "f(a)" }], "activeSignature": 0 }))], "errors": [] })),
    );
    let mut ext = Extensions::default();
    let mut p = json!({ "path": "a.rs", "version": "v", "rev": 2, "slot": "files.editor.completion", "dirty": false,
        "position": { "line": 1, "col": 2 }, "trigger": "." });
    let a = ext.extend(&mut core.clone(), "", &p).unwrap();
    assert_eq!(core.sent()[0]["args"]["trigger"], ".");
    assert_eq!(a["results"][0]["incomplete"], true);
    assert!(a["results"][0].get("activeSignature").is_none());
    p["slot"] = json!("files.editor.signature");
    p["trigger"] = json!("(");
    let a = ext.extend(&mut core.clone(), "", &p).unwrap();
    assert_eq!(core.sent()[1]["args"]["trigger"], "(");
    assert_eq!(a["results"][0]["activeSignature"], 0);
    assert!(a["results"][0].get("incomplete").is_none());
    p["trigger"] = json!(1);
    assert!(ext.extend(&mut core.clone(), "", &p).unwrap_err().contains("trigger"));
}

#[test]
fn completion_in_a_dirty_buffer_asks_the_live_contributors_with_the_text() {
    let core = FakeCore::default();
    let mut ext = Extensions::default();
    let live = json!({ "path": "a.rs", "base": "v", "rev": 4, "slots": [], "text": "x.\n" });
    ext.live(&mut core.clone(), "", &live, &|| Duration::ZERO).unwrap();
    let p = json!({ "path": "a.rs", "version": "v", "rev": 4, "slot": "files.editor.completion", "dirty": true,
        "position": { "line": 1, "col": 2 }, "trigger": "." });
    ext.extend(&mut core.clone(), "", &p).unwrap();
    let sent = core.sent();
    assert_eq!(sent[0]["live"], true);
    assert_eq!(sent[0]["args"]["text"], "x.\n");
    assert_eq!(sent[0]["args"]["trigger"], ".");
}

#[test]
fn the_placed_jump_slots_are_relayed_with_their_position() {
    for slot in ["files.editor.type-definition", "files.editor.implementation", "files.editor.references"] {
        let core = FakeCore::default();
        let p = json!({ "path": "a.rs", "version": "v", "rev": 2, "slot": slot, "dirty": false, "position": { "line": 3, "col": 5 } });
        Extensions::default().extend(&mut core.clone(), "", &p).unwrap();
        let sent = core.sent();
        assert_eq!(sent.len(), 1, "{slot}");
        assert_eq!(sent[0]["slot"], slot);
        assert_eq!(sent[0]["args"]["position"], json!({ "line": 3, "col": 5 }));
        assert_eq!(sent[0]["args"]["version"], "v");
        assert!(sent[0].get("live").is_none());
    }
    let p = json!({ "path": "a.rs", "version": "v", "rev": 2, "slot": "files.editor.typeDef", "dirty": false, "position": { "line": 3, "col": 5 } });
    assert!(
        Extensions::default()
            .extend(&mut FakeCore::default(), "", &p)
            .unwrap_err()
            .contains("not a slot Files offers")
    );
}

#[test]
fn live_keeps_the_text_applies_changes_and_asks_for_it_whole_when_lost() {
    let core = FakeCore::default();
    core.answer(
        "files.editor.diagnostics",
        Ok(json!({ "results": [result("demo", 0, json!({ "items": [diag(1)], "rev": 2 }))], "errors": [] })),
    );
    let mut ext = Extensions::default();
    let slots = json!(["files.editor.diagnostics", "files.editor.hover"]);
    let first = json!({ "path": "a.txt", "base": "v", "rev": 1, "slots": slots, "text": "one\ntwo\n" });
    ext.live(&mut core.clone(), "", &first, &|| Duration::ZERO).unwrap();
    // Changes since rev 1: "one" becomes "TODO one".
    let next = json!({ "path": "a.txt", "base": "v", "rev": 2, "slots": slots, "since": 1, "changes": [{ "from": 0, "to": 0, "insert": "TODO " }] });
    let answer = ext.live(&mut core.clone(), "", &next, &|| Duration::ZERO).unwrap();
    assert_eq!(answer["results"][0]["rev"], 2);
    assert_eq!(answer["results"][0]["slot"], "files.editor.diagnostics");
    let sent = core.sent();
    // Only the pushed slots go live; hover is asked at a place.
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[1],
        json!({ "slot": "files.editor.diagnostics", "live": true, "args": { "path": "a.txt", "language": "text", "base": "v", "rev": 2, "text": "TODO one\ntwo\n" } })
    );
    // Changes from a rev Files does not hold: the widget is asked for the whole text.
    let stale = json!({ "path": "a.txt", "base": "v", "rev": 3, "slots": slots, "since": 1, "changes": [] });
    assert_eq!(
        ext.live(&mut core.clone(), "", &stale, &|| Duration::ZERO).unwrap(),
        json!({ "results": [], "resync": true })
    );
    let unknown = json!({ "path": "b.txt", "base": "v", "rev": 3, "slots": slots, "since": 2, "changes": [] });
    assert_eq!(ext.live(&mut core.clone(), "", &unknown, &|| Duration::ZERO).unwrap()["resync"], true);
    // Changes that do not fit the text kept drop it.
    let bad = json!({ "path": "a.txt", "base": "v", "rev": 3, "slots": slots, "since": 2, "changes": [{ "from": 999, "to": 999, "insert": "x" }] });
    assert_eq!(ext.live(&mut core.clone(), "", &bad, &|| Duration::ZERO).unwrap()["resync"], true);
    let after = json!({ "path": "a.txt", "base": "v", "rev": 4, "slots": slots, "since": 3, "changes": [] });
    assert_eq!(ext.live(&mut core.clone(), "", &after, &|| Duration::ZERO).unwrap()["resync"], true);
}

#[test]
fn live_starts_no_slot_call_past_its_budget_and_asks_the_left_out_first_next() {
    // Each slot.call takes 3 s: the first two start (at 0 and 3 s), the third would start at 6 s.
    let core = FakeCore {
        cost: Duration::from_secs(3),
        ..FakeCore::default()
    };
    let clock = core.clock.clone();
    let mut ext = Extensions::default();
    let slots = json!(["files.editor.gutter", "files.editor.diagnostics", "files.editor.lens"]);
    let p = json!({ "path": "a.rs", "base": "v", "rev": 1, "slots": slots, "text": "x" });
    ext.live(&mut core.clone(), "", &p, &|| clock.get()).unwrap();
    let asked: Vec<Value> = core.sent().iter().map(|s| s["slot"].clone()).collect();
    assert_eq!(asked, ["files.editor.gutter", "files.editor.diagnostics"]);
    assert!(clock.get() < START_WITHIN + Duration::from_secs(10) + Duration::from_secs(1));
    // The next call starts with the slot left out.
    clock.set(Duration::ZERO);
    let p = json!({ "path": "a.rs", "base": "v", "rev": 2, "slots": slots, "since": 1, "changes": [] });
    ext.live(&mut core.clone(), "", &p, &|| clock.get()).unwrap();
    assert_eq!(core.sent()[2]["slot"], "files.editor.lens");
    // Past the budget from the start, nothing is called but the text is still taken.
    let late = FakeCore::default();
    let p = json!({ "path": "a.rs", "base": "v", "rev": 3, "slots": slots, "since": 2, "changes": [] });
    assert_eq!(ext.live(&mut late.clone(), "", &p, &|| START_WITHIN).unwrap(), json!({ "results": [] }));
    assert!(late.sent().is_empty());
    let p = json!({ "path": "a.rs", "base": "v", "rev": 4, "slots": slots, "since": 3, "changes": [] });
    assert!(ext.live(&mut late.clone(), "", &p, &|| Duration::ZERO).unwrap().get("resync").is_none());
}

#[test]
fn symbols_are_pushed_and_highlights_are_placed() {
    let core = FakeCore::default();
    let mut ext = Extensions::default();
    // Symbols: asked at once with no position, live too.
    let p = json!({ "path": "a.rs", "version": "v", "rev": 1, "slot": "files.editor.symbols", "dirty": true });
    ext.extend(&mut core.clone(), "", &p).unwrap();
    assert_eq!(
        core.sent()[0],
        json!({ "slot": "files.editor.symbols", "args": { "path": "a.rs", "language": "rust", "rev": 1, "version": "v" } })
    );
    let live = json!({ "path": "a.rs", "base": "v", "rev": 2, "slots": ["files.editor.symbols", "files.editor.highlights"], "text": "x" });
    ext.live(&mut core.clone(), "", &live, &|| Duration::ZERO).unwrap();
    let asked: Vec<Value> = core.sent().iter().map(|s| s["slot"].clone()).collect();
    assert_eq!(asked, ["files.editor.symbols", "files.editor.symbols"], "highlights are not pushed");
    // Highlights: asked at a place, with the text when the buffer is dirty.
    let at = json!({ "path": "a.rs", "version": "v", "rev": 2, "slot": "files.editor.highlights", "dirty": true, "position": { "line": 1, "col": 0 } });
    ext.extend(&mut core.clone(), "", &at).unwrap();
    let sent = core.sent();
    let last = sent.last().unwrap();
    assert_eq!(last["slot"], "files.editor.highlights");
    assert_eq!(last["live"], true);
    assert_eq!(last["args"]["position"], json!({ "line": 1, "col": 0 }));
    assert_eq!(last["args"]["text"], "x");
}

#[test]
fn inlay_hints_and_folding_are_pushed_and_format_is_placed_with_its_options() {
    let core = FakeCore::default();
    let mut ext = Extensions::default();
    let live =
        json!({ "path": "a.rs", "base": "v", "rev": 2, "slots": ["files.editor.inlay-hints", "files.editor.folding", "files.editor.format"], "text": "x" });
    ext.live(&mut core.clone(), "", &live, &|| Duration::ZERO).unwrap();
    let asked: Vec<Value> = core.sent().iter().map(|s| s["slot"].clone()).collect();
    assert_eq!(asked, ["files.editor.inlay-hints", "files.editor.folding"], "format is not pushed");
    let range = json!({ "from": { "line": 1, "col": 0 }, "to": { "line": 2, "col": 0 } });
    let options = json!({ "tabSize": 2, "insertSpaces": true });
    let at = json!({ "path": "a.rs", "version": "v", "rev": 2, "slot": "files.editor.format", "dirty": true, "range": range, "options": options });
    ext.extend(&mut core.clone(), "", &at).unwrap();
    let sent = core.sent();
    let last = sent.last().unwrap();
    assert_eq!((last["slot"].as_str(), last["live"].as_bool()), (Some("files.editor.format"), Some(true)));
    assert_eq!(last["args"]["range"], range);
    assert_eq!(last["args"]["options"], options);
    assert_eq!(last["args"]["text"], "x");
    for bad in [json!({ "tabSize": 0, "insertSpaces": true }), json!({ "tabSize": 4 }), json!("tabs")] {
        let mut p = at.clone();
        p["options"] = bad;
        assert!(ext.extend(&mut core.clone(), "", &p).is_err());
    }
}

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
