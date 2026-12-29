use super::*;
use serde_json::json;

/// The task, which these scenarios always fit (it is an error only past the limit).
fn task(settings: &Settings, run_id: &str, scenario: &Scenario) -> String {
    super::task(settings, run_id, scenario).unwrap()
}

fn scenario() -> Scenario {
    Scenario {
        id: "sign-in".into(),
        name: "Sign in".into(),
        script: "dev".into(),
        tags: vec!["auth".into(), "smoke".into()],
        goal: "A user signs in.".into(),
        steps: vec!["Open the app".into(), "Click Sign in".into()],
        expected: "The home page opens.".into(),
        proposed: false,
    }
}

fn of(values: serde_json::Value) -> Settings {
    Settings::from_values(&values)
}

#[test]
fn settings_default_and_stay_in_range() {
    assert_eq!(of(json!({})), Settings::default());
    assert_eq!(of(json!({ "video": "always" })).video, "always");
    assert_eq!(of(json!({ "video": "off" })).video, "off");
    assert_eq!(of(json!({ "video": "odd" })).video, "failures");
    assert_eq!(of(json!({ "costCapUsd": 0 })).cost_cap_usd, 0.0);
    assert_eq!(of(json!({ "costCapUsd": 0.5 })).cost_cap_usd, 0.5);
    assert_eq!(of(json!({ "costCapUsd": -1 })).cost_cap_usd, 2.0);
    assert_eq!(of(json!({ "timeCapMinutes": 0 })).time_cap_minutes, 1);
    assert_eq!(of(json!({ "timeCapMinutes": 45 })).time_cap_minutes, 45);
    // The settings of the automation are gone: they change nothing.
    let old = json!({ "target": "plugin", "instances": 3, "checks": ["ui"] });
    assert_eq!(of(old), Settings::default());
}

#[test]
fn the_task_holds_the_run_the_scenario_and_the_orders() {
    let text = task(&Settings::default(), "r1766300000000ab12", &scenario());
    for part in [
        "qa.tester",
        "Run id: r1766300000000ab12",
        "Scenario: Sign in",
        "Runner script: dev",
        "Tags: auth, smoke",
        "Goal:\nA user signs in.",
        "Steps:\n1. Open the app\n2. Click Sign in\n",
        "Expected:\nThe home page opens.",
        "qa.begin_run first, with runId \"r1766300000000ab12\"",
        "runner.start",
        "own worktree",
        "browser tools",
        "qa.add_finding",
        ".papote/qa/runs/r1766300000000ab12/",
        "runs/r1766300000000ab12/<file>",
        "runner.stop",
        "qa.end_run",
        "Never edit a file, commit or push",
        "more than $2.00",
        "more than 20 minutes",
        "only when something fails",
    ] {
        assert!(text.contains(part), "missing {part:?} in\n{text}");
    }
    let mut bare = scenario();
    bare.tags.clear();
    assert!(task(&Settings::default(), "r1a", &bare).contains("Tags: none"));
}

#[test]
fn the_video_and_the_caps_follow_the_settings() {
    let mut s = Settings {
        video: "off",
        cost_cap_usd: 0.0,
        time_cap_minutes: 1,
    };
    let text = task(&s, "r1a", &scenario());
    assert!(text.contains("never record one"));
    assert!(text.contains("lasted more than 1 minute,"));
    assert!(!text.contains('$'));
    s.video = "always";
    let text = task(&s, "r1a", &scenario());
    assert!(text.contains("record a video of the whole scenario"));
    assert!(text.contains("runs/r1a/<file>"));
}

#[test]
fn a_task_too_long_stays_under_the_limit_cuts_nothing_and_keeps_the_run_id() {
    let mut long = scenario();
    long.goal = "g".repeat(4000);
    long.expected = "e".repeat(4000);
    long.steps = vec!["s".repeat(500); 50];
    let text = task(&Settings::default(), "r1766300000000ab12", &long);
    assert!(text.chars().count() <= MAX_TASK, "{}", text.chars().count());
    assert!(text.starts_with("You are qa.tester."));
    assert!(text.matches("r1766300000000ab12").count() >= 7);
    assert!(!text.contains("left out") && !text.contains("eeeeeeeeee"));
    assert!(text.contains("qa.read_scenario { id: \"sign-in\" }"));
    assert!(text.ends_with("you only look and report."));
}

#[test]
fn the_task_tells_to_report_a_known_problem_that_still_happens() {
    let text = task(&Settings::default(), "r1a", &scenario());
    assert!(text.contains(KNOWN_RULE));
    assert!(KNOWN_RULE.contains("exactly the same title"));
}
