//! Switching a Note both ways, through the view's `dashboard.save` and the tools, on a temporary
//! folder.

use crate::outputs::{DIR, IGNORE};
use crate::store::FILE;
use crate::tests::{Core, automation, call, events, folder, note, plugin_with, tool, write_file};
use serde_json::{Value, json};
use std::path::Path;

/// Saves `d_first` with `panels` as the view does; the answer.
fn save(p: &mut crate::tests::P, panels: Value) -> Value {
    let read = call(p, "dashboards.read", json!({}))["result"].clone();
    let mut d = read["dashboards"][0].clone();
    d["panels"] = panels;
    call(p, "dashboard.save", json!({ "version": read["version"], "dashboard": d }))
}

fn config(p: &mut crate::tests::P, panel: usize) -> Value {
    call(p, "dashboards.read", json!({}))["result"]["dashboards"][0]["panels"][panel]["config"].clone()
}

fn output(dir: &Path, panel: &str) -> Option<Value> {
    let text = std::fs::read_to_string(dir.join(DIR).join(format!("{panel}.json"))).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

#[test]
fn automating_a_note_moves_its_text_to_this_computers_output_in_the_same_save() {
    let dir = folder();
    let core = Core::default();
    let mut p = plugin_with(&dir, &core);
    save(
        &mut p,
        json!([note("p_n", 1, json!({ "text": "By hand" })), note("p_m", 2, json!({ "text": "Old" }))]),
    );
    events(&mut p);

    // The view saves the automation alone: the text the note had is the one moved. A text saved
    // with the automation wins over it.
    let saved = save(
        &mut p,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap") })),
            note("p_m", 2, json!({ "automation": automation("Other"), "text": "Typed last" }))
        ]),
    );
    assert!(saved["result"]["version"].is_string(), "{saved}");
    assert_eq!(
        config(&mut p, 0),
        json!({ "automation": automation("Recap") }),
        "no text is left in the shared file"
    );
    assert_eq!(config(&mut p, 1), json!({ "automation": automation("Other") }));
    let kept = output(&dir, "p_n").unwrap();
    assert_eq!(
        (kept["text"].clone(), kept["run"].clone(), kept["version"].clone()),
        (json!("By hand"), Value::Null, json!(1))
    );
    assert_eq!(output(&dir, "p_m").unwrap()["text"], "Typed last");
    assert_eq!(std::fs::read_to_string(dir.join(DIR).join(IGNORE)).unwrap(), "*\n");
    let names: Vec<String> = events(&mut p)
        .into_iter()
        .map(|(name, data)| format!("{name} {}", data["panel"].as_str().unwrap_or("")))
        .collect();
    assert_eq!(names, ["changed ", "output p_n", "output p_m", "automation "]);
    assert_eq!(core.synced().last().unwrap().as_array().unwrap().len(), 2);

    // A text saved beside an automation that was already there is kept, and moves nothing.
    save(
        &mut p,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap"), "text": "beside" })),
            note("p_m", 2, json!({ "automation": automation("Other") }))
        ]),
    );
    assert_eq!(config(&mut p, 0)["text"], "beside");
    assert_eq!(output(&dir, "p_n").unwrap()["text"], "By hand");
    // And the Assistant's write_note is refused there: it would never be shown.
    let (refused, err) = tool(&mut p, "write_note", json!({ "panel": "p_n", "text": "x" }));
    assert!(err && refused.as_str().unwrap().contains("is an automated note"), "{refused}");
}

#[test]
fn a_note_with_no_text_is_automated_without_an_output_and_a_text_too_long_to_keep_is_refused() {
    let dir = folder();
    let core = Core::default();
    let mut p = plugin_with(&dir, &core);
    // A new panel saved automated at once, and a note whose text is only spaces: no output file.
    save(
        &mut p,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap") })),
            note("p_m", 2, json!({ "text": "  \n" }))
        ]),
    );
    save(
        &mut p,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap") })),
            note("p_m", 2, json!({ "automation": automation("Other") }))
        ]),
    );
    assert!(!dir.join(DIR).exists());
    assert_eq!(config(&mut p, 1), json!({ "automation": automation("Other") }));

    // The output limit is lower than the config's: a text the output could not hold stays where
    // it is, and nothing is saved.
    crate::tests::tell(&mut p, "papote/settings.changed", json!({ "settings": { "maxOutputKB": 1 } }));
    save(&mut p, json!([note("p_n", 1, json!({}))]));
    save(&mut p, json!([note("p_n", 1, json!({ "text": "x".repeat(2000) }))]));
    assert_eq!(config(&mut p, 0)["text"].as_str().unwrap().len(), 2000);
    let before = std::fs::read_to_string(dir.join(FILE)).unwrap();
    let refused = save(&mut p, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let why = refused["error"]["message"].as_str().unwrap();
    assert!(why.starts_with("Too large: 2 KB, at most 1 KB: the text of Note p_n cannot be kept"), "{why}");
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), before);
    assert!(output(&dir, "p_n").is_none());
}

#[test]
fn making_a_note_manual_again_writes_the_last_output_as_its_text_and_deletes_the_file() {
    let dir = folder();
    let core = Core::default();
    write_file(
        &dir,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap"), "text": "stale, from a pull" })),
            note("p_none", 2, json!({ "automation": automation("Never run"), "text": "stale too" })),
            note("p_bad", 3, json!({ "automation": automation("Broken") })),
        ]),
    );
    let mut p = plugin_with(&dir, &core);
    let run = json!({ "key": "p_n", "run": "r_1", "conversation": "c_1", "ok": true, "text": "# Today\nAll quiet." });
    assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "written": true }));
    std::fs::write(dir.join(DIR).join("p_bad.json"), "{ not json").unwrap();

    let saved = save(
        &mut p,
        json!([
            note("p_n", 1, json!({ "text": "stale, from a pull" })),
            note("p_none", 2, json!({ "text": "stale too" })),
            note("p_bad", 3, json!({}))
        ]),
    );
    assert!(saved["result"]["version"].is_string(), "{saved}");
    // The last output replaces the stale text; with none here, or one that cannot be read, the
    // note is empty.
    assert_eq!(config(&mut p, 0), json!({ "text": "# Today\nAll quiet." }));
    assert_eq!(config(&mut p, 1), json!({}));
    assert_eq!(config(&mut p, 2), json!({}));
    for panel in ["p_n", "p_none", "p_bad"] {
        assert!(!dir.join(DIR).join(format!("{panel}.json")).exists(), "{panel}");
    }
    assert_eq!(core.synced().last().unwrap(), &json!([]), "the core is told they are no longer listed");
}

#[test]
fn an_output_too_long_for_a_panels_settings_keeps_the_note_automated() {
    let dir = folder();
    let core = Core::default();
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let mut p = plugin_with(&dir, &core);
    // 20 KB: under the output's 32 KB, over a panel's 16 KB.
    let run = json!({ "key": "p_n", "run": "r_1", "conversation": "c_1", "ok": true, "text": "x".repeat(20 * 1024) });
    assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "written": true }));
    let before = std::fs::read_to_string(dir.join(FILE)).unwrap();
    let refused = save(&mut p, json!([note("p_n", 1, json!({}))]));
    let why = refused["error"]["message"].as_str().unwrap();
    assert!(
        why.starts_with("Too large: this panel's settings would be 20.0 KB") && why.ends_with("it stays automated."),
        "{why}"
    );
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), before);
    assert!(output(&dir, "p_n").is_some());
}

#[test]
fn removing_a_panel_or_its_dashboard_deletes_its_output() {
    let dir = folder();
    let core = Core::default();
    write_file(
        &dir,
        json!([
            note("p_a", 1, json!({ "automation": automation("A") })),
            note("p_b", 2, json!({ "automation": automation("B") }))
        ]),
    );
    let mut p = plugin_with(&dir, &core);
    for key in ["p_a", "p_b"] {
        let run = json!({ "key": key, "run": "r_1", "conversation": "c_1", "ok": true, "text": "out" });
        assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "written": true }));
    }
    events(&mut p);
    let (removed, err) = tool(&mut p, "remove_panel", json!({ "panel": "p_a" }));
    assert!(!err, "{removed}");
    assert!(output(&dir, "p_a").is_none() && output(&dir, "p_b").is_some());
    // The views are told, so one showing it forgets it.
    let told = |p: &mut crate::tests::P| -> Vec<Value> { events(p).into_iter().filter(|(name, _)| name == "output").map(|(_, data)| data).collect() };
    assert_eq!(told(&mut p), [json!({ "panel": "p_a" })]);
    // The view's save without the panel, too.
    save(&mut p, json!([]));
    assert!(output(&dir, "p_b").is_none());
    assert_eq!(told(&mut p), [json!({ "panel": "p_b" })]);
    assert_eq!(core.synced().last().unwrap(), &json!([]));
}

#[test]
fn an_output_written_under_a_higher_limit_still_becomes_the_text() {
    let dir = folder();
    let core = Core::default();
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let mut p = plugin_with(&dir, &core);
    // 8 KB written under the default 32 KB; the limit is then lowered to 4 KB, for new runs only.
    let run = json!({ "key": "p_n", "run": "r_1", "conversation": "c_1", "ok": true, "text": "x".repeat(8 * 1024) });
    assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "written": true }));
    crate::tests::tell(&mut p, "papote/settings.changed", json!({ "settings": { "maxOutputKB": 4 } }));
    let saved = save(&mut p, json!([note("p_n", 1, json!({}))]));
    assert!(saved["result"]["version"].is_string(), "{saved}");
    assert_eq!(config(&mut p, 0)["text"].as_str().unwrap().len(), 8 * 1024);
    assert!(output(&dir, "p_n").is_none());
}
