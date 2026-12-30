// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use serde_json::json;

fn preset(prompt: &str, syntax: &str, inputs: Value) -> PreparedPreset {
    serde_json::from_value(json!({
        "id": "own.1", "plugin": "own", "place": "new-menu", "places": ["new-menu", "start"],
        "title": "T", "prompt": prompt, "syntax": syntax, "inputs": inputs,
        "needsDialog": false, "needs": [], "priority": 0, "hidden": false, "edited": false,
        "missing": [],
    }))
    .unwrap()
}

fn request(v: Value) -> RunRequest {
    let get = |k: &str| v.get(k).cloned().unwrap_or(json!({}));
    RunRequest {
        place: "new-menu".into(),
        facts: serde_json::from_value(get("facts")).unwrap(),
        inputs: serde_json::from_value(get("inputs")).unwrap(),
        selection: v
            .get("selection")
            .and_then(|s| s.as_str())
            .map(str::to_owned),
        file: v.get("file").and_then(|s| s.as_str()).map(str::to_owned),
        env: serde_json::from_value(get("env")).unwrap(),
    }
}

fn machine(name: &str) -> Option<String> {
    (name == "GITHUB_USER").then(|| "sebastien".to_owned())
}

fn papote(name: &str) -> Option<String> {
    match name {
        "workspace" => Some("Papote".into()),
        "branch" => Some("dev".into()),
        _ => None,
    }
}

const REVIEW: &str = "Hi, I am {{ env.GITHUB_USER }}. Review {{ input.ticket }} on \
{{ papote.branch }} in {{ fact.workspace }}{% if input.urgent %} (urgent){% endif %}\
{% for f in input.files %}\n- {{ f }}{% endfor %}";

fn inputs() -> Value {
    json!([
        { "name": "ticket", "type": "text", "required": true },
        { "name": "urgent", "type": "bool" },
        { "name": "files", "type": "list" },
    ])
}

#[test]
fn a_start_renders_the_template_from_every_namespace() {
    let p = preset(REVIEW, "jinja", inputs());
    let req = request(json!({
        "facts": { "workspace": "dev" },
        "inputs": { "ticket": "PAP-482", "urgent": true, "files": ["a.rs", "", "b.rs"] },
    }));
    let got = render_preset(&p, &req, papote, machine).unwrap();
    assert_eq!(
        got.text,
        "Hi, I am sebastien. Review PAP-482 on dev in dev (urgent)\n- a.rs\n- b.rs"
    );
    assert_eq!(
        got.env,
        [EnvUse {
            name: "GITHUB_USER".into(),
            set: true
        }]
    );
    assert_eq!(got.papote["branch"], "dev");
    assert_eq!(got.papote.len(), 1, "only the values it used");
    assert_eq!(got.inputs, ["files", "ticket", "urgent"]);
}

#[test]
fn an_empty_optional_input_renders_empty_never_undefined() {
    let p = preset(
        "[{{ input.note }}|{% if input.on %}yes{% else %}no{% endif %}|{{ input.l | length }}]",
        "jinja",
        json!([
            { "name": "note", "type": "multi" },
            { "name": "on", "type": "bool" },
            { "name": "l", "type": "list" },
        ]),
    );
    let got = render_preset(&p, &request(json!({})), papote, machine).unwrap();
    assert_eq!(got.text, "[|no|0]");
}

#[test]
fn a_legacy_template_renders_from_the_facts() {
    let p = preset(
        "Explain {path} in {workspace} ({plugin}) {{ok}}",
        "legacy",
        json!([]),
    );
    let req = request(json!({ "facts": { "path": "a.rs", "workspace": "dev" } }));
    let got = render_preset(&p, &req, papote, machine).unwrap();
    assert_eq!(got.text, "Explain a.rs in dev (own) {ok}");
}

#[test]
fn selection_and_file_come_from_the_request() {
    let p = preset(
        "{{ papote.file }}:{{ papote.selection }}",
        "jinja",
        json!([]),
    );
    let req = request(json!({ "selection": "x = 1", "file": "src/a.rs" }));
    let got = render_preset(&p, &req, papote, machine).unwrap();
    assert_eq!(got.text, "src/a.rs:x = 1");
    assert_eq!(got.papote["selection"], "x = 1");
    // Not given: undefined, so an error unless the template says `default`.
    let err = render_preset(&p, &request(json!({})), papote, machine).unwrap_err();
    assert!(matches!(err, RunError::Template(_)), "{err:?}");
    let soft = preset(
        "{{ papote.selection | default('none') }}",
        "jinja",
        json!([]),
    );
    let got = render_preset(&soft, &request(json!({})), papote, machine).unwrap();
    assert_eq!(got.text, "none");
}

#[test]
fn a_missing_env_value_is_an_error_naming_the_variable_unless_given_for_the_start() {
    let p = preset(
        "{{ env.TOKEN_X }} {{ env.GITHUB_USER }}",
        "jinja",
        json!([]),
    );
    let err = render_preset(&p, &request(json!({})), papote, machine).unwrap_err();
    let RunError::Template(e) = err else {
        panic!("expected a template error");
    };
    assert!(e.message.contains("env.TOKEN_X"), "{e}");
    assert!(!e.message.contains("sebastien"), "never another value: {e}");

    let req = request(json!({ "env": { "TOKEN_X": "one-off", "GITHUB_USER": "ignored" } }));
    let got = render_preset(&p, &req, papote, machine).unwrap();
    assert_eq!(
        got.text, "one-off sebastien",
        "the machine wins when it has the name"
    );
    let set: Vec<(&str, bool)> = got.env.iter().map(|e| (e.name.as_str(), e.set)).collect();
    assert_eq!(set, [("GITHUB_USER", true), ("TOKEN_X", false)]);
}

#[test]
fn only_the_names_the_template_spells_out_are_read() {
    let p = preset("{{ env.GITHUB_USER }}", "jinja", json!([]));
    let asked = std::cell::RefCell::new(Vec::new());
    let env_of = |n: &str| {
        asked.borrow_mut().push(n.to_owned());
        machine(n)
    };
    let req = request(json!({ "env": { "OTHER": "v" } }));
    render_preset(&p, &req, |_| panic!("no papote value is used"), env_of).unwrap();
    assert_eq!(*asked.borrow(), ["GITHUB_USER"]);
}

#[test]
fn a_bad_request_is_invalid_and_a_bad_template_carries_its_line() {
    let p = preset("{{ input.ticket }}", "jinja", inputs());
    let invalid = |req: RunRequest| match render_preset(&p, &req, papote, machine) {
        Err(RunError::Invalid(m)) => m,
        other => panic!("expected Invalid, got {other:?}"),
    };
    let mut elsewhere = request(json!({ "inputs": { "ticket": "t" } }));
    elsewhere.place = "files.tree-row".into();
    assert!(invalid(elsewhere).contains("not offered at the place"));
    assert!(invalid(request(json!({}))).contains("required"));
    assert!(invalid(request(json!({ "inputs": { "ticket": "t", "x": 1 } }))).contains("no input"));
    let long = "x".repeat(MAX_RUN_TEXT_CHARS + 1);
    assert!(
        invalid(request(
            json!({ "inputs": { "ticket": "t" }, "selection": long })
        ))
        .contains("selection")
    );
    let many: serde_json::Map<String, Value> = (0..=MAX_RUN_NAMES)
        .map(|i| (format!("f{i}"), json!("v")))
        .collect();
    assert!(
        invalid(request(
            json!({ "inputs": { "ticket": "t" }, "facts": many })
        ))
        .contains("at most")
    );

    let broken = preset("line one\n{% if x %}oops", "jinja", json!([]));
    let RunError::Template(e) =
        render_preset(&broken, &request(json!({})), papote, machine).unwrap_err()
    else {
        panic!("expected a template error");
    };
    assert!(e.message.contains("does not check"), "{e}");
}

#[test]
fn a_template_naming_an_undeclared_input_is_refused() {
    let p = preset("{{ input.nope }}", "jinja", json!([]));
    let err = render_preset(&p, &request(json!({})), papote, machine).unwrap_err();
    let RunError::Template(e) = err else {
        panic!("expected a template error");
    };
    assert!(e.message.contains("input.nope"), "{e}");
}

#[test]
fn an_undefined_fact_is_an_error_with_the_line() {
    let p = preset("one\ntwo {{ fact.message }}", "jinja", json!([]));
    let err = render_preset(&p, &request(json!({})), papote, machine).unwrap_err();
    let RunError::Template(e) = err else {
        panic!("expected a template error");
    };
    assert_eq!(e.line, Some(2), "{e}");
}
