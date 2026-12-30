//! A `prepared` item with several places, the New menu place and declared inputs, read from a
//! manifest.

use super::manifest::{Manifest, ManifestError, parse};
use serde_json::{Value, json};

fn manifest(menu: Value) -> Value {
    json!({
        "id": "files", "name": "Files", "version": "0.1.0", "api": 1,
        "offer": { "editor": { "kind": "menu", "context": { "path": "string" } } },
        "contribute": { "shell.menu": [menu] }
    })
}

fn read(menu: Value) -> Result<Manifest, ManifestError> {
    parse(&manifest(menu).to_string())
}

fn refused(menu: Value) -> String {
    match read(menu) {
        Err(ManifestError::Invalid(t)) => t,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

fn entry(extra: Value) -> Value {
    let mut base = json!({ "id": "p", "title": "P", "prepared": { "prompt": "Hi {workspace}" } });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    base
}

#[test]
fn a_single_place_reads_as_a_list_of_one() {
    let m = read(entry(json!({ "place": "start" }))).unwrap();
    let e = &m.contribute.menus[0];
    assert_eq!(
        (e.place.as_str(), e.places.as_slice()),
        ("start", ["start".to_owned()].as_slice())
    );
    assert_eq!(e.each_place().collect::<Vec<_>>(), ["start"]);
    let served = serde_json::to_value(e).unwrap();
    assert_eq!(served["place"], "start");
    assert_eq!(served["places"], json!(["start"]));
}

#[test]
fn a_list_of_places_reads_and_the_first_is_the_old_place() {
    let m = read(entry(
        json!({ "places": ["new-menu", "start", "files.editor"] }),
    ))
    .unwrap();
    let e = &m.contribute.menus[0];
    assert_eq!(e.places, ["new-menu", "start", "files.editor"]);
    assert_eq!(e.place, "new-menu");
}

#[test]
fn a_menu_item_that_is_not_a_preset_keeps_its_lone_place_and_no_list() {
    let m = read(json!({ "id": "c", "place": "files.editor", "title": "C",
                         "submenu": "core:viewers" }))
    .unwrap();
    let e = &m.contribute.menus[0];
    assert!(e.places.is_empty());
    assert_eq!(e.each_place().collect::<Vec<_>>(), ["files.editor"]);
    let served = serde_json::to_value(e).unwrap();
    assert!(served.get("places").is_none(), "{served}");
}

#[test]
fn the_places_are_checked() {
    let both = refused(entry(json!({ "place": "start", "places": ["new-menu"] })));
    assert!(both.contains("`place` and `places`"), "{both}");
    let none = refused(entry(json!({})));
    assert!(none.contains("needs a `place`"), "{none}");
    let twice = refused(entry(json!({ "places": ["start", "start"] })));
    assert!(twice.contains("twice"), "{twice}");
    let bad = refused(entry(json!({ "places": ["start", "nowhere"] })));
    assert!(bad.contains("nowhere"), "{bad}");
    let many: Vec<String> = (0..9).map(|i| format!("files.menu{i}")).collect();
    assert!(refused(entry(json!({ "places": many }))).contains("at most 8"));
    let plain = refused(json!({ "id": "c", "places": ["files.editor"], "title": "C",
                                "handler": "copy" }));
    assert!(
        plain.contains("only a `prepared` item takes `places`"),
        "{plain}"
    );
    let item = refused(entry(json!({ "places": ["start", "conversation/item"] })));
    assert!(item.contains("conversation/item"), "{item}");
}

#[test]
fn the_new_menu_takes_presets_only_and_gives_two_facts() {
    read(entry(json!({ "place": "new-menu" }))).unwrap();
    let plain = refused(json!({ "id": "c", "place": "new-menu", "title": "C", "handler": "copy" }));
    assert!(plain.contains("takes only `prepared` items"), "{plain}");
    let fact = refused(entry(json!({ "place": "new-menu",
        "prepared": { "prompt": "{path}" } })));
    assert!(
        fact.contains("{path}") && fact.contains("\"new-menu\""),
        "{fact}"
    );
    assert!(fact.contains("it gives plugin, workspace"), "{fact}");
}

#[test]
fn a_place_that_lacks_a_fact_is_fine_while_another_serves_the_template() {
    let prepared = json!({ "prompt": "Look at {path}" });
    read(entry(
        json!({ "places": ["new-menu", "files.editor"], "prepared": prepared }),
    ))
    .unwrap();
    let all = refused(entry(
        json!({ "places": ["new-menu", "start"], "prepared": prepared }),
    ));
    assert!(all.contains("{path}"), "{all}");
}

#[test]
fn inputs_are_read_checked_and_the_template_may_name_only_those() {
    let ok = json!({ "prompt": "Review {{ input.ticket }}", "syntax": "jinja",
                     "inputs": [{ "name": "ticket", "type": "text", "required": true }] });
    let m = read(entry(json!({ "place": "start", "prepared": ok }))).unwrap();
    let p = m.contribute.menus[0].prepared.as_ref().unwrap();
    assert_eq!(p.inputs.len(), 1);
    let served = serde_json::to_value(p).unwrap();
    assert_eq!(served["inputs"][0]["type"], "text");

    let undeclared = refused(entry(json!({ "place": "start",
        "prepared": { "prompt": "{{ input.nope }}", "syntax": "jinja" } })));
    assert!(undeclared.contains("input.nope"), "{undeclared}");
    let bad_name = refused(entry(json!({ "place": "start",
        "prepared": { "prompt": "x", "inputs": [{ "name": "a-b", "type": "text" }] } })));
    assert!(
        bad_name.contains("`prepared.inputs`") && bad_name.contains("a-b"),
        "{bad_name}"
    );
    let unknown = refused(entry(json!({ "place": "start",
        "prepared": { "prompt": "x", "inputs": [{ "name": "a", "type": "radio" }] } })));
    assert!(
        unknown.contains("radio") || unknown.contains("variant"),
        "{unknown}"
    );
}

#[test]
fn a_plugin_preset_still_cannot_name_an_env_variable() {
    let err = refused(entry(json!({ "places": ["new-menu", "start"],
        "prepared": { "prompt": "{{ env.HOME }}", "syntax": "jinja" } })));
    assert!(
        err.contains("env.HOME") && err.contains("only your own"),
        "{err}"
    );
}
