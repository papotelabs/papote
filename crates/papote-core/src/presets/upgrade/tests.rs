// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::prepared_template::{RenderContext, render_as};
use serde_json::json;

fn change(v: serde_json::Value) -> PresetChange {
    serde_json::from_value(v).unwrap()
}

fn render_fact(prompt: &str, syntax: TemplateSyntax, facts: &[(&str, &str)]) -> String {
    let mut ctx = RenderContext::default();
    for (k, v) in facts {
        ctx.fact.insert((*k).into(), (*v).into());
    }
    render_as(prompt, syntax, &ctx).unwrap()
}

#[test]
fn a_single_place_becomes_a_list_of_one() {
    let up = change(json!({ "place": "start", "title": "T", "prompt": "P" })).upgraded();
    assert_eq!(up.place, None);
    assert_eq!(up.places, Some(vec!["start".to_owned()]));
    assert_eq!(up.each_place(), ["start"]);
}

#[test]
fn places_already_set_win_over_a_stale_place() {
    let up = change(json!({ "place": "start", "places": ["new-menu", "start"] })).upgraded();
    assert_eq!(up.places, Some(vec!["new-menu".into(), "start".into()]));
    assert_eq!(up.place, None);
}

#[test]
fn a_legacy_template_is_converted_and_marked_jinja() {
    let before = change(json!({ "place": "start", "title": "T",
        "prompt": "Explain {path} in {workspace}. {{braces}} stay; {{%if%}} too" }));
    let facts = [("path", "a.rs"), ("workspace", "dev")];
    let text_before = render_fact(before.prompt.as_deref().unwrap(), before.syntax, &facts);
    let up = before.upgraded();
    assert_eq!(up.syntax, TemplateSyntax::Jinja);
    let text_after = render_fact(up.prompt.as_deref().unwrap(), up.syntax, &facts);
    assert_eq!(
        text_after, text_before,
        "the converted template says the same"
    );
    assert!(
        text_after.starts_with("Explain a.rs in dev. {braces}"),
        "{text_after}"
    );
    let stored = serde_json::to_value(&up).unwrap();
    assert_eq!(stored["syntax"], "jinja");
    assert!(stored.get("place").is_none(), "{stored}");
}

#[test]
fn every_kind_of_legacy_text_keeps_its_meaning() {
    let cases = [
        ("plain", "plain"),
        ("{a}", "A"),
        ("{a}{a}", "AA"),
        ("{{}}", "{}"),
        ("{{a}}", "{a}"),
        ("x {{ y }} z", "x { y } z"),
        ("{{%for%}}", "{%for%}"),
        ("{{#c#}}", "{#c#}"),
        ("100% {a}", "100% A"),
        ("{c-d}", "CD"),
    ];
    for (legacy, want) in cases {
        let up = change(json!({ "prompt": legacy })).upgraded();
        let got = render_fact(
            up.prompt.as_deref().unwrap(),
            up.syntax,
            &[("a", "A"), ("c-d", "CD")],
        );
        assert_eq!(got, want, "{legacy:?}");
    }
}

#[test]
fn upgrading_twice_changes_nothing() {
    let once = change(json!({ "place": "start", "title": "T", "prompt": "Hi {{x}} {workspace}" }))
        .upgraded();
    assert_eq!(once.clone().upgraded(), once);
    let mut saved = BTreeMap::new();
    saved.insert(
        PresetId::own(1),
        change(json!({ "place": "start", "prompt": "a {b}" })),
    );
    saved.insert(
        PresetId::parse("files.review").unwrap(),
        change(json!({ "title": "Mine" })),
    );
    saved.insert(
        PresetId::of_place("start"),
        change(json!({ "wandHidden": true })),
    );
    let first = rows_to_upgrade(&saved);
    assert_eq!(first.len(), 1, "only the legacy own row");
    assert_eq!(first[0].0, PresetId::own(1));
    saved.extend(first);
    assert!(
        rows_to_upgrade(&saved).is_empty(),
        "nothing left to rewrite"
    );
}

#[test]
fn an_override_without_a_prompt_and_a_jinja_row_are_left_alone() {
    let hidden = change(json!({ "hidden": true, "order": 2 }));
    assert_eq!(hidden.clone().upgraded(), hidden);
    let jinja = change(json!({ "places": ["start"], "prompt": "{{ fact.x }}", "syntax": "jinja" }));
    assert_eq!(jinja.clone().upgraded(), jinja);
}

#[test]
fn a_template_that_does_not_read_or_would_pass_the_cap_stays_legacy() {
    let broken = change(json!({ "prompt": "a { b" }));
    assert_eq!(broken.clone().upgraded(), broken);
    // `{a}` grows to `{{ fact.a }}`: a text at the cap no longer fits once converted.
    let full = "{a}".repeat(MAX_PROMPT_CHARS / 3);
    let long = change(json!({ "prompt": full }));
    assert_eq!(long.clone().upgraded(), long);
}
