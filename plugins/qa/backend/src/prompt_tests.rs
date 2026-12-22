use super::*;
use serde_json::json;

fn of(values: Value) -> String {
    prompt(&Settings::from_values(&values))
}

#[test]
fn the_defaults_are_the_manifests() {
    let s = Settings::from_values(&json!({}));
    assert_eq!(s, Settings::default());
    assert_eq!(
        (s.instances, s.video, s.time_cap_minutes),
        (1, "failures", 20)
    );
    assert_eq!(s.checks.len(), 5);
    let text = prompt(&s);
    assert!(text.contains("pick the Runner script that serves the app (runner.list_scripts)"));
    assert!(text.contains("1 copy of the app"));
    assert!(text.contains("$2.00") && text.contains("20 minutes"));
    assert!(text.contains("only when something fails"));
}

#[test]
fn the_target_names_a_script_the_plugin_or_nothing() {
    assert!(of(json!({ "target": "plugin" })).contains("workspace's own plugin (.papote/plugin)"));
    let named = of(json!({ "target": " dev-agent-test " }));
    assert!(
        named.contains("the Runner script \"dev-agent-test\""),
        "{named}"
    );
    assert!(!named.contains("runner.list_scripts"));
    let long = of(json!({ "target": "x".repeat(100) }));
    assert!(long.contains(&"x".repeat(60)) && !long.contains(&"x".repeat(61)));
    let lines = of(json!({ "target": "a\nb" }));
    assert!(lines.contains("\"ab\""), "{lines}");
}

#[test]
fn the_copies_are_counted_and_kept_in_range() {
    assert!(of(json!({ "instances": 3 })).contains("3 copies of the app at once"));
    assert!(of(json!({ "instances": 9 })).contains("4 copies"));
    assert!(of(json!({ "instances": 0 })).contains("1 copy"));
    assert!(of(json!({ "instances": "two" })).contains("1 copy"));
}

#[test]
fn only_the_ticked_checks_are_named() {
    let text = of(json!({ "checks": ["accessibility", "bugs", "nonsense"] }));
    assert!(text.contains("bugs (something broken)"));
    assert!(text.contains("accessibility"));
    assert!(!text.contains("differences from the spec"));
    assert!(!text.contains("small window widths"));
    assert!(!text.contains("how the screens look"));
    let none = of(json!({ "checks": [] }));
    assert!(none.contains("No check is ticked"));
    assert!(!none.contains("Check only these"));
}

#[test]
fn videos_are_never_on_failures_or_always() {
    assert!(of(json!({ "video": "off" })).contains("never record one"));
    assert!(of(json!({ "video": "always" })).contains("every scenario"));
    assert!(of(json!({ "video": "failures" })).contains("only when something fails"));
    assert!(of(json!({ "video": "other" })).contains("only when something fails"));
}

#[test]
fn the_caps_say_when_to_stop() {
    let text = of(json!({ "costCapUsd": 0.5, "timeCapMinutes": 7 }));
    assert!(
        text.contains("$0.50 or lasted more than 7 minutes"),
        "{text}"
    );
    assert!(text.contains("end_run with state stopped"));
    let free = of(json!({ "costCapUsd": 0, "timeCapMinutes": 0 }));
    assert!(
        !free.contains('$') && free.contains("more than 1 minute,"),
        "{free}"
    );
    assert!(of(json!({ "costCapUsd": -3 })).contains("$2.00"));
}

#[test]
fn the_rules_of_an_unattended_run_are_always_there() {
    let text = of(json!({}));
    for part in [
        "unattended run",
        "nobody answers cards",
        "kind bug, severity medium",
        "QA could not <what you tried to do>",
        "begin_run first and end_run last",
        "Stop every Runner run you started",
        "Never fix anything",
        "mark_fixed",
    ] {
        assert!(text.contains(part), "{part}");
    }
}

#[test]
fn the_prompt_is_stable_and_within_the_core_s_cap() {
    let values = json!({
        "target": "y".repeat(500), "instances": 4, "video": "always",
        "costCapUsd": 123456.789, "timeCapMinutes": 99999,
    });
    let (a, b) = (of(values.clone()), of(values));
    assert_eq!(a, b);
    assert!(!a.is_empty() && a.chars().count() <= MAX_PROMPT);
    assert_eq!(of(json!({})), of(json!({ "unknown": 1 })));
    assert_ne!(of(json!({})), of(json!({ "instances": 2 })));
}
