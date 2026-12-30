//! The `syntax` marker of a person's preset: checked as the language it names.

use super::merge::narrow;
use super::tests::plugins;
use super::*;
use serde_json::{Value, json};

fn change(v: Value) -> PresetChange {
    serde_json::from_value(v).unwrap()
}

fn own(prompt: &str, syntax: Option<&str>) -> PresetChange {
    let mut v = json!({ "place": "start", "title": "T", "prompt": prompt });
    if let Some(s) = syntax {
        v["syntax"] = json!(s);
    }
    change(v)
}

#[test]
fn an_own_jinja_preset_may_read_the_environment() {
    check_own(&own(
        "{{ env.GITHUB_USER | default('me') }} in {{ fact.workspace }}",
        Some("jinja"),
    ))
    .unwrap();
}

#[test]
fn an_own_jinja_preset_is_checked_at_its_core_place() {
    let e = check_own(&own("{{ fact.message }}", Some("jinja"))).unwrap_err();
    assert!(e.contains("{message}") && e.contains("\"start\""), "{e}");
    let e = check_own(&own("{% if fact.workspace %}", Some("jinja"))).unwrap_err();
    assert!(e.contains("line 1"), "{e}");
}

#[test]
fn without_the_marker_a_template_is_legacy() {
    // Legacy: `{{` and `}}` are literal braces, so this names no fact and no variable.
    check_own(&own("{{ fact.message }}", None)).unwrap();
    let e = check_own(&own("{message}", None)).unwrap_err();
    assert!(e.contains("{message}"), "{e}");
    assert_eq!(own("x", None).syntax, TemplateSyntax::Legacy);
}

#[test]
fn the_marker_is_stored_only_when_it_is_set_and_keeps_old_rows_legacy() {
    let old = change(json!({ "prompt": "Review {path}" }));
    assert_eq!(old.syntax, TemplateSyntax::Legacy);
    assert_eq!(
        serde_json::to_value(&old).unwrap(),
        json!({ "prompt": "Review {path}" })
    );
    let new = change(json!({ "prompt": "{{ fact.path }}", "syntax": "jinja" }));
    let stored = serde_json::to_value(&new).unwrap();
    assert_eq!(stored["syntax"], "jinja");
    assert_eq!(change(stored), new);
    assert!(!new.is_empty());
}

#[test]
fn a_marker_goes_with_a_prompt() {
    let e = check_override(&change(json!({ "syntax": "jinja" }))).unwrap_err();
    assert!(e.contains("goes with a `prompt`"), "{e}");
    check_override(&change(
        json!({ "prompt": "{{ fact.a }}", "syntax": "jinja" }),
    ))
    .unwrap();
    let e = check_override(&change(
        json!({ "prompt": "{{ env[x] }}", "syntax": "jinja" }),
    ));
    assert!(e.unwrap_err().contains("computed name"));
}

#[test]
fn an_override_equal_to_the_shipped_prompt_is_kept_only_when_the_marker_differs() {
    let snapshot = plugins();
    let review = snapshot
        .views()
        .flat_map(|v| v.menus.iter())
        .find(|m| m.id == "review")
        .unwrap();
    let same = narrow(change(json!({ "prompt": "Review {path}" })), review);
    assert!(same.is_empty(), "{same:?}");
    let other = change(json!({ "prompt": "Review {path}", "syntax": "jinja" }));
    assert_eq!(narrow(other.clone(), review), other);
}
