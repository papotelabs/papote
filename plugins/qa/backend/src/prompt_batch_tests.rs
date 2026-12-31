use super::*;

/// The task of a batch these tests always list whole (it is an error only past the limit).
fn batch_task(settings: &Settings, runs: &[(&str, &Scenario)]) -> String {
    super::batch_task(settings, "b1a", runs).unwrap()
}

fn scenario(id: &str, script: &str) -> Scenario {
    Scenario {
        id: id.into(),
        name: format!("Name of {id}"),
        script: script.into(),
        tags: vec![],
        goal: format!("Goal of {id}."),
        steps: vec![format!("Open {id}"), "Click".into()],
        expected: format!("Expected of {id}."),
        proposed: false,
    }
}

fn many(n: usize) -> (Vec<String>, Vec<Scenario>) {
    let ids = (0..n).map(|i| format!("r17000{i}ab")).collect();
    let scenarios = (0..n).map(|i| scenario(&format!("s{i}"), "dev")).collect();
    (ids, scenarios)
}

fn pairs<'a>(ids: &'a [String], s: &'a [Scenario]) -> Vec<(&'a str, &'a Scenario)> {
    ids.iter().map(String::as_str).zip(s).collect()
}

#[test]
fn the_batch_task_holds_every_run_and_the_path_of_each_scenario_not_its_text() {
    let (ids, s) = many(2);
    let text = batch_task(&Settings::default(), &pairs(&ids, &s));
    for part in [
        "qa.tester",
        "these 2 QA scenarios",
        "- r170000ab: Name of s0 (s0)",
        "Run id: r170001ab",
        "Scenario id: s1",
        "Runner script: dev",
        "File: .papote/qa/scenarios/s0.md",
        "File: .papote/qa/scenarios/s1.md",
        "qa.read_scenario (id s0, runId r170000ab) just before you play it",
        "qa.read_scenario (id s1, runId r170001ab) just before you play it",
        "- r170000ab: Videos: record one only when something fails",
        "Call qa.begin_run for every run",
    ] {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
    for gone in ["Goal of s0", "Open s1", "Expected of s1", "Steps:"] {
        assert!(!text.contains(gone), "{gone:?} should not be in\n{text}");
    }
    assert!(text.chars().count() <= MAX_TASK);
}

#[test]
fn the_batch_sets_up_one_environment_and_ends_each_run_on_its_own() {
    let mut s = vec![
        scenario("a", "dev"),
        scenario("b", "api"),
        scenario("c", "dev"),
    ];
    s[1].tags = vec!["x".into()];
    let ids: Vec<String> = ["r1a", "r2a", "r3a"].map(String::from).to_vec();
    let text = batch_task(&Settings::default(), &pairs(&ids, &s));
    for part in [
        "Set up the environment ONCE",
        "(\"api\", \"dev\")",
        "(never once per scenario)",
        "Open the browser once",
        "one after another",
        "qa.end_run as soon as its scenario is done",
        "stop what you started",
        "with the runId of the scenario it belongs to",
        "Tags: x",
        "Tags: none",
    ] {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
    assert!(
        !text.contains("call_agent"),
        "three scenarios are not split"
    );
}

#[test]
fn more_than_three_scenarios_may_go_to_child_conversations() {
    let (ids, s) = many(4);
    let text = batch_task(&Settings::default(), &pairs(&ids, &s));
    for part in [
        "papote.call_agent",
        "mode \"start\"",
        "agent \"qa.tester\"",
        "workingFolder \"caller\"",
        "never starts or stops the app",
        "scenario file paths",
        "the app's URL",
        "papote.wait_conversation",
        "stop the app yourself",
    ] {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
    for part in LEFTOVERS {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
    assert!(text.contains("qa.read_batch { batch: \"b1a\" }"), "{text}");
}

/// What a batch task that hands scenarios to children says of waiting long and of the runs a
/// child left unfinished.
pub(crate) const LEFTOVERS: [&str; 8] = [
    "timeoutSeconds",
    "600",
    "only when every child left is needs-you",
    "Runner tab",
    "only pending or running ones are left",
    "Begin a pending one first",
    "failed with the reason when its child finished without ending it",
    "stopped when a cap or a stop on purpose ended the child",
];

#[test]
fn a_batch_named_for_read_batch_still_fits_with_the_whole_waiting_text() {
    let n = 2000;
    let text = named(&Settings::default(), "b1767000000000zz", n);
    assert!(text.chars().count() <= MAX_TASK, "{}", text.chars().count());
    for part in LEFTOVERS {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
    assert!(text.contains("qa.read_batch { batch: \"b1767000000000zz\" }"));
}

#[test]
fn the_caps_are_the_runs_caps_times_the_number_of_scenarios() {
    let (ids, s) = many(4);
    let settings = Settings {
        video: "off",
        cost_cap_usd: 1.5,
        time_cap_minutes: 10,
    };
    let text = batch_task(&settings, &pairs(&ids, &s));
    assert!(text.contains("has cost more than $6.00 or lasted more than 40 minutes"));
    assert!(text.contains("the batch of 4 runs"));
    assert!(text.contains("- r170003ab: Videos: never record one."));
    let free = Settings {
        video: "always",
        cost_cap_usd: 0.0,
        time_cap_minutes: 1,
    };
    let (ids, s) = many(2);
    let text = batch_task(&free, &pairs(&ids, &s));
    assert!(text.contains("lasted more than 2 minutes") && !text.contains("has cost"));
    assert!(text.contains("save it under .papote/qa/runs/r170000ab/"));
}

#[test]
fn a_long_batch_stays_within_the_limit_and_keeps_every_path() {
    let (ids, mut s) = many(10);
    for (i, sc) in s.iter_mut().enumerate() {
        sc.steps = (0..50)
            .map(|n| format!("step {n} {}", "x".repeat(400)))
            .collect();
        sc.goal = format!("Goal {i} {}", "g".repeat(3000));
        sc.expected = format!("Expected {i} {}", "e".repeat(3000));
    }
    let text = batch_task(&Settings::default(), &pairs(&ids, &s));
    assert!(text.chars().count() <= MAX_TASK);
    for (i, id) in ids.iter().enumerate() {
        assert!(text.contains(&format!("Run id: {id}")));
        assert!(text.contains(&format!("File: .papote/qa/scenarios/s{i}.md")));
    }
    assert!(!text.contains("Goal 0 g") && !text.contains("Expected 0 e"));
    assert!(!text.contains("step 0 xxx"));
}
