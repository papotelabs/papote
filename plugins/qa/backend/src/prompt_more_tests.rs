// The task text under stress: a huge scenario, unicode, the settings. A child of plugin_tests.rs.
use crate::prompt::*;
use crate::scenario::Scenario;
use serde_json::json;

const RUN: &str = "r1766300000000ab12";

/// The task, which these scenarios always fit (it is an error only past the limit).
fn task(settings: &Settings, run_id: &str, scenario: &Scenario) -> String {
    crate::prompt::task(settings, run_id, scenario).unwrap()
}

fn scenario() -> Scenario {
    Scenario {
        id: "sign-in".into(),
        name: "Sign in".into(),
        script: "dev".into(),
        tags: vec!["auth".into()],
        goal: "A user signs in.".into(),
        steps: vec!["Open the app".into(), "Click Sign in".into()],
        expected: "The home page opens.".into(),
        proposed: false,
    }
}

fn huge() -> Scenario {
    let mut s = scenario();
    s.name = "n".repeat(120);
    s.script = "s".repeat(60);
    s.tags = (0..10).map(|i| format!("{i}{}", "t".repeat(29))).collect();
    s.goal = "g".repeat(4000);
    s.steps = (1..=50)
        .map(|i| format!("{}{i}", "x".repeat(498)))
        .collect();
    s.expected = "e".repeat(4000);
    s
}

fn rule_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("Videos:") || l.starts_with("Limits:"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_huge_scenario_makes_a_task_within_the_limit_that_keeps_the_run_id_and_the_rules() {
    let small = task(&Settings::default(), RUN, &scenario());
    let big = task(&Settings::default(), RUN, &huge());
    assert!(big.chars().count() <= MAX_TASK, "{}", big.chars().count());
    assert_eq!(big.matches(RUN).count(), small.matches(RUN).count());
    assert_eq!(rule_lines(&big), rule_lines(&small));
    assert_eq!(rule_lines(&big).len(), 2);
    for part in [
        "Scenario: nnnn",
        &format!("Runner script: {}", "s".repeat(60)),
        "qa.begin_run first",
        "qa.end_run last",
        "Never edit a file, commit or push",
        "read it whole with qa.read_scenario",
    ] {
        assert!(big.contains(part), "missing {part:?}");
    }
    assert!(!big.contains("left out") && !big.contains("Expected:\neeee"));
}

#[test]
fn a_huge_scenario_gives_none_of_its_steps_rather_than_some() {
    let big = task(&Settings::default(), RUN, &huge());
    let steps = big
        .lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()) && l.contains("xxxx"))
        .count();
    assert_eq!(steps, 0, "{big}");
}

#[test]
fn a_huge_goal_is_never_cut_the_scenario_is_read_whole_instead() {
    let mut s = scenario();
    s.goal = "g".repeat(4000);
    s.expected = "e".repeat(4000);
    s.steps = vec!["y".repeat(500); 50];
    let text = task(&Settings::default(), RUN, &s);
    assert!(text.chars().count() <= MAX_TASK);
    assert!(!text.contains("gggggggggg") && !text.contains("1. yyyy"));
    assert!(text.contains("Run id: r1766300000000ab12"));
    assert!(text.contains("qa.read_scenario { id: \"sign-in\" }"));
    assert!(text.ends_with("you only look and report."));
}

#[test]
fn a_scenario_just_under_the_limit_is_given_whole() {
    let mut s = scenario();
    s.steps = vec!["z".repeat(500); 20];
    let text = task(&Settings::default(), RUN, &s);
    assert!(text.chars().count() <= MAX_TASK);
    assert!(!text.contains("left out here"));
    assert_eq!(text.matches(&"z".repeat(500)).count(), 20);
}

#[test]
fn a_multibyte_label_is_shortened_on_a_character_boundary_with_a_visible_mark() {
    let mut s = huge();
    s.name = "é".repeat(300);
    s.goal = "日本".repeat(2000);
    s.expected = "ü".repeat(4000);
    s.steps = vec!["é€".repeat(250); 50];
    let text = task(&Settings::default(), RUN, &s);
    assert!(text.chars().count() <= MAX_TASK);
    assert!(text.contains(RUN));
    let shown = format!("Scenario: {}…\n", "é".repeat(LABEL));
    assert!(text.contains(&shown), "{text}");
    assert!(!text.contains("left out") && !text.contains("日本日本"));
    assert!(text.ends_with("you only look and report."));
}

#[test]
fn a_task_has_no_steps_section_filler_when_the_scenario_has_none() {
    let mut s = scenario();
    s.steps.clear();
    s.goal.clear();
    s.expected.clear();
    let text = task(&Settings::default(), RUN, &s);
    assert!(text.contains("Steps:\n\nExpected:"));
    assert!(text.contains(RUN));
}

#[test]
fn the_video_rule_has_three_forms_and_each_names_the_run_folder() {
    for (video, part) in [
        ("off", "never record one"),
        ("failures", "only when something fails"),
        ("always", "record a video of the whole scenario"),
    ] {
        let s = Settings::from_values(&json!({ "video": video }));
        let text = task(&s, RUN, &scenario());
        assert!(text.contains(part), "{video}");
        if video != "off" {
            assert!(text.contains(&format!(".papote/qa/runs/{RUN}/")), "{video}");
        }
    }
}

#[test]
fn the_caps_line_follows_the_cost_and_time_settings() {
    let line = |values: serde_json::Value| {
        let text = task(&Settings::from_values(&values), RUN, &scenario());
        text.lines()
            .find(|l| l.starts_with("Limits:"))
            .unwrap()
            .to_owned()
    };
    assert!(line(json!({})).contains("has cost more than $5.00 or lasted more than 20 minutes"));
    assert!(line(json!({ "costCapUsd": 12.5 })).contains("$12.50"));
    assert!(
        line(json!({ "costCapUsd": 0 }))
            .starts_with("Limits: as soon as the run lasted more than 20 minutes")
    );
    assert!(line(json!({ "timeCapMinutes": 1 })).contains("1 minute,"));
    assert!(line(json!({ "timeCapMinutes": 2 })).contains("2 minutes,"));
    assert!(line(json!({ "timeCapMinutes": 0 })).contains("1 minute,"));
    assert!(line(json!({ "timeCapMinutes": 1000 })).contains("1000 minutes"));
    assert!(line(json!({})).ends_with("end the run with state stopped."));
}

#[test]
fn settings_of_the_wrong_type_keep_the_defaults() {
    let wrong = json!({ "video": 5, "costCapUsd": "9", "timeCapMinutes": -3 });
    assert_eq!(Settings::from_values(&wrong), Settings::default());
    let float = json!({ "timeCapMinutes": 1.5, "costCapUsd": null });
    assert_eq!(Settings::from_values(&float), Settings::default());
    assert_eq!(Settings::from_values(&json!(null)), Settings::default());
    assert_eq!(Settings::from_values(&json!([1])), Settings::default());
}
