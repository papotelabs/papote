// The agent's compact list, `read_scenario` and the scenario text `begin_run` answers: a child of
// plugin_tests.rs, which holds the fixture.
use super::*;

fn saved(f: &mut Fixture, dir: &str, name: &str) {
    f.result(
        "saveScenario",
        json!({
            "dir": dir, "name": name, "script": "dev", "tags": ["auth"], "goal": "A goal",
            "steps": ["One", "Two"], "expected": "It works",
        }),
    );
}

#[test]
fn the_agents_list_is_compact_and_the_views_list_is_whole() {
    let mut f = fixture();
    saved(&mut f, "", "Sign in");
    saved(&mut f, "auth/login", "Deep one");
    let listed = f.tool("list_scenarios", json!({}));
    let rows = listed["scenarios"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let mut keys: Vec<&str> = row
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["dir", "id", "last", "name", "proposed", "script", "tags"]
        );
    }
    assert_eq!(listed["dirs"], json!(["auth", "auth/login"]));
    assert_eq!(listed["problems"], json!([]));
    let view = f.result("scenarios", json!({}));
    assert_eq!(view["scenarios"][0]["steps"], json!(["One", "Two"]));
    assert_eq!(view["scenarios"][0]["goal"], "A goal");
}

#[test]
fn two_hundred_scenarios_fit_well_under_the_answer_limit() {
    let mut f = fixture();
    for n in 0..200 {
        saved(&mut f, "area/sub", &format!("Scenario number {n}"));
    }
    let listed = f.tool("list_scenarios", json!({}));
    assert_eq!(listed["scenarios"].as_array().unwrap().len(), 200);
    assert!(listed.to_string().len() < 30_000);
}

#[test]
fn a_scenario_is_read_whole_with_its_last_run() {
    let mut f = fixture();
    saved(&mut f, "", "Sign in");
    let one = f.tool("read_scenario", json!({ "id": "sign-in" }));
    assert_eq!(
        one,
        json!({
            "id": "sign-in", "dir": "", "name": "Sign in", "script": "dev", "tags": ["auth"],
            "goal": "A goal", "steps": ["One", "Two"], "expected": "It works",
            "proposed": false, "last": null, "folder": ".",
        })
    );
    let run = f.begin();
    let again = f.tool("read_scenario", json!({ "id": "sign-in" }));
    assert_eq!(again["last"]["runId"], run);
    assert_eq!(again["last"]["state"], "running");
}

#[test]
fn a_scenario_in_a_nested_folder_is_read_by_its_whole_id() {
    let mut f = fixture();
    saved(&mut f, "auth/login", "Sign in");
    let one = f.tool("read_scenario", json!({ "id": "auth/login/sign-in" }));
    assert_eq!(one["dir"], "auth/login");
    assert_eq!(one["steps"], json!(["One", "Two"]));
}

#[test]
fn an_unknown_or_bad_scenario_id_is_refused_clearly() {
    let mut f = fixture();
    saved(&mut f, "", "Sign in");
    let why = f
        .call("read_scenario", json!({ "id": "nope" }))
        .unwrap_err();
    assert!(why.contains("No scenario has the id nope"), "{why}");
    assert!(f.call("read_scenario", json!({ "id": "../x" })).is_err());
    assert!(f.call("read_scenario", json!({})).is_err());
}

#[test]
fn begin_run_answers_the_scenarios_full_text() {
    let mut f = fixture();
    saved(&mut f, "auth", "Sign in");
    let begun = f.tool(
        "begin_run",
        json!({ "scenario": "auth/sign-in", "branch": "dev" }),
    );
    assert_eq!(begun["scenario"]["steps"], json!(["One", "Two"]));
    assert_eq!(begun["scenario"]["goal"], "A goal");
    assert_eq!(begun["scenario"]["expected"], "It works");
    assert!(begun["runId"].is_string());
}
