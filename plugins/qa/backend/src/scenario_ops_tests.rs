// What saveScenario, deleteScenario, scenarios and the tools do on the scenario files. A child of
// plugin_tests.rs, which holds the fixture; scenario_handler_tests.rs holds the first cases.
use super::*;

fn input(name: &str) -> Value {
    json!({
        "name": name, "script": "dev", "tags": ["auth"], "goal": "A goal",
        "steps": ["One", "Two"], "expected": "It works",
    })
}

fn edit(id: &str, name: &str) -> Value {
    let mut a = input(name);
    a["id"] = json!(id);
    a
}

fn scenario_file(f: &Fixture, id: &str) -> std::path::PathBuf {
    f.qa_dir().join(format!("scenarios/{id}.md"))
}

fn names(list: &Value) -> Vec<String> {
    let all = list["scenarios"].as_array().unwrap();
    all.iter()
        .map(|s| s["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_rename_removes_the_old_file_and_every_run_follows() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    let (first, second) = (f.begin(), f.begin());
    f.tool("end_run", json!({ "runId": first, "state": "done" }));
    f.clock.set(f.clock.get() + 1000);
    let pending = f.result("createRun", json!({ "scenario": "sign-in" }))["runId"]
        .as_str()
        .unwrap()
        .to_owned();
    f.events();
    let saved = f.result("saveScenario", edit("sign-in", "Log in"));
    assert_eq!(saved["id"], "log-in");
    assert_eq!(f.events(), 1);
    assert!(!scenario_file(&f, "sign-in").exists());
    assert!(scenario_file(&f, "log-in").exists());
    for run in [&first, &second, &pending] {
        let stored = f.file(&format!("runs/{run}/run.json"));
        assert_eq!(stored["scenario"], "log-in", "{run}");
    }
    assert_eq!(
        f.file(&format!("runs/{second}/run.json"))["state"],
        "running"
    );
    let runs = f.result("runs", json!({ "scenario": "log-in" }));
    assert_eq!(runs["runs"].as_array().unwrap().len(), 3);
    assert_eq!(
        f.result("runs", json!({ "scenario": "sign-in" }))["runs"],
        json!([])
    );
    let list = f.result("scenarios", json!({}));
    assert_eq!(list["scenarios"][0]["last"]["runId"], json!(pending));
}

#[test]
fn a_rename_leaves_the_runs_of_other_scenarios_alone() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    f.result("saveScenario", input("Other"));
    let mine = f.begin();
    let mut other = run_args();
    other["scenario"] = json!("other");
    let theirs = f.tool("begin_run", other)["runId"]
        .as_str()
        .unwrap()
        .to_owned();
    f.result("saveScenario", edit("sign-in", "Log in"));
    assert_eq!(
        f.file(&format!("runs/{mine}/run.json"))["scenario"],
        "log-in"
    );
    assert_eq!(
        f.file(&format!("runs/{theirs}/run.json"))["scenario"],
        "other"
    );
}

#[test]
fn an_edit_that_keeps_the_id_overwrites_the_file_in_place() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    let run = f.begin();
    let mut changed = edit("sign-in", "SIGN   in!");
    changed["steps"] = json!(["Only"]);
    let saved = f.result("saveScenario", changed);
    assert_eq!(
        (saved["id"].as_str(), saved["name"].as_str()),
        (Some("sign-in"), Some("SIGN   in!"))
    );
    assert_eq!(saved["steps"], json!(["Only"]));
    let files: Vec<_> = std::fs::read_dir(f.qa_dir().join("scenarios"))
        .unwrap()
        .collect();
    assert_eq!(files.len(), 1);
    assert_eq!(
        f.file(&format!("runs/{run}/run.json"))["scenario"],
        "sign-in"
    );
}

#[test]
fn a_refused_rename_changes_nothing() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    f.result("saveScenario", input("Other"));
    let run = f.begin();
    let before = (
        std::fs::read(scenario_file(&f, "sign-in")).unwrap(),
        std::fs::read(scenario_file(&f, "other")).unwrap(),
    );
    f.events();
    let why = f.error("saveScenario", edit("sign-in", "other"));
    assert!(why.contains("already has the id other"), "{why}");
    assert_eq!(f.events(), 0);
    let after = (
        std::fs::read(scenario_file(&f, "sign-in")).unwrap(),
        std::fs::read(scenario_file(&f, "other")).unwrap(),
    );
    assert_eq!(before, after);
    assert_eq!(
        f.file(&format!("runs/{run}/run.json"))["scenario"],
        "sign-in"
    );
}

#[test]
fn the_person_saving_clears_the_agents_mark_even_on_a_rename() {
    let mut f = fixture();
    f.tool("save_scenario", input("Checkout"));
    assert!(
        std::fs::read_to_string(scenario_file(&f, "checkout"))
            .unwrap()
            .contains("proposedBy")
    );
    let saved = f.result("saveScenario", edit("checkout", "Check out"));
    assert_eq!(saved["proposed"], false);
    let text = std::fs::read_to_string(scenario_file(&f, "check-out")).unwrap();
    assert!(!text.contains("proposedBy"), "{text}");
    assert!(!scenario_file(&f, "checkout").exists());
}

#[test]
fn a_bad_edit_names_what_is_wrong() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    for id in ["../x", "Sign In", "", "a//b"] {
        let why = f.error("saveScenario", edit(id, "Sign in"));
        assert!(why.contains("not a scenario id"), "{id:?}: {why}");
    }
    let mut empty_name = edit("sign-in", "???");
    empty_name["id"] = json!("sign-in");
    assert!(
        f.error("saveScenario", empty_name)
            .contains("letter or digit")
    );
    let mut extra = edit("sign-in", "Sign in");
    extra["colour"] = json!("red");
    assert!(f.error("saveScenario", extra).contains("unknown argument"));
    assert!(
        std::fs::read_to_string(scenario_file(&f, "sign-in"))
            .unwrap()
            .contains("A goal")
    );
}

#[test]
fn deleting_is_quiet_about_a_scenario_that_is_gone_and_refuses_a_bad_id() {
    let mut f = fixture();
    assert_eq!(
        f.result("deleteScenario", json!({ "id": "nothing" })),
        json!({})
    );
    for id in ["..", "a//b", "A", ""] {
        let why = f.error("deleteScenario", json!({ "id": id }));
        assert!(why.contains("not a scenario id"), "{id:?}: {why}");
    }
    assert!(!f.error("deleteScenario", json!({})).is_empty());
    assert!(
        f.error("deleteScenario", json!({ "id": "a", "x": 1 }))
            .contains("unknown argument")
    );
}

#[test]
fn a_deleted_scenario_cannot_be_run_again_but_its_run_stays_listed() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    let run = f.begin();
    f.result("deleteScenario", json!({ "id": "sign-in" }));
    let why = f.error("createRun", json!({ "scenario": "sign-in" }));
    assert!(why.contains("No scenario has the id sign-in"), "{why}");
    let runs = f.result("runs", json!({ "scenario": "sign-in" }))["runs"].clone();
    assert_eq!(runs[0]["id"], json!(run));
    assert_eq!(runs[0]["scenarioName"], "Sign in");
    f.tool("end_run", json!({ "runId": run, "state": "done" }));
}

#[test]
fn a_broken_file_is_a_problem_and_the_others_still_list() {
    let mut f = fixture();
    f.result("saveScenario", input("Good one"));
    f.result("saveScenario", input("Another good"));
    let dir = f.qa_dir().join("scenarios");
    let broken = [
        ("empty.md", ""),
        ("unclosed.md", "---\nname: A\nscript: s\n"),
        ("noname.md", "---\nscript: s\n---\n"),
        ("noscript.md", "---\nname: A\n---\n"),
        ("upper-Case.md", "---\nname: A\nscript: s\n---\n"),
    ];
    for (file, text) in broken {
        std::fs::write(dir.join(file), text).unwrap();
    }
    std::fs::write(dir.join("binary.md"), [0xff, 0xfe, 0x00, 0x80]).unwrap();
    std::fs::create_dir(dir.join("folder.md")).unwrap();
    std::fs::write(dir.join("readme.txt"), "x").unwrap();
    let list = f.result("scenarios", json!({}));
    assert_eq!(names(&list), ["Another good", "Good one"]);
    let problems = list["problems"].as_array().unwrap();
    let files: Vec<&str> = problems
        .iter()
        .map(|p| p["file"].as_str().unwrap())
        .collect();
    assert_eq!(
        files,
        [
            ".papote/qa/scenarios/binary.md",
            ".papote/qa/scenarios/empty.md",
            ".papote/qa/scenarios/folder.md",
            ".papote/qa/scenarios/noname.md",
            ".papote/qa/scenarios/noscript.md",
            ".papote/qa/scenarios/unclosed.md",
            ".papote/qa/scenarios/upper-Case.md",
        ]
    );
    for p in problems {
        assert!(!p["problem"].as_str().unwrap().is_empty(), "{p}");
    }
    let by_file = |name: &str| {
        problems
            .iter()
            .find(|p| p["file"].as_str().unwrap().ends_with(name))
            .unwrap()["problem"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(by_file("noname.md").contains("no name"));
    assert!(by_file("noscript.md").contains("no script"));
    assert!(by_file("unclosed.md").contains("never closed"));
    assert!(by_file("upper-Case.md").contains("not a scenario id"));
    assert!(by_file("binary.md").contains("could not be read"));
    assert_eq!(
        std::fs::read_to_string(dir.join("noname.md")).unwrap(),
        "---\nscript: s\n---\n"
    );
}

#[test]
fn a_broken_file_is_never_taken_over_by_a_new_scenario_and_creating_a_run_names_it() {
    let mut f = fixture();
    let dir = f.qa_dir().join("scenarios");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sign-in.md"), "hand written, no front matter").unwrap();
    let why = f.error("saveScenario", input("Sign in"));
    assert!(why.contains("already has the id sign-in"), "{why}");
    let why = f.call("save_scenario", input("Sign in")).unwrap_err();
    assert!(why.contains("already has the id sign-in"), "{why}");
    let why = f.error("createRun", json!({ "scenario": "sign-in" }));
    assert!(
        why.contains("sign-in.md") && why.contains("front matter"),
        "{why}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("sign-in.md")).unwrap(),
        "hand written, no front matter"
    );
    // The person may repair it by saving it as an edit.
    let saved = f.result("saveScenario", edit("sign-in", "Sign in"));
    assert_eq!(saved["id"], "sign-in");
    assert!(
        f.result("scenarios", json!({}))["problems"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_file_edited_by_hand_with_windows_line_ends_is_listed() {
    let mut f = fixture();
    let dir = f.qa_dir().join("scenarios");
    std::fs::create_dir_all(&dir).unwrap();
    let text = "\u{feff}---\r\nname: Hand made\r\nscript: dev\r\ntags:\r\n  - a\r\n---\r\n## Goal\r\nG\r\n## Steps\r\n1. One\r\n2. Two\r\n## Expected\r\nE\r\n";
    std::fs::write(dir.join("hand-made.md"), text).unwrap();
    let list = f.result("scenarios", json!({}));
    assert_eq!(list["problems"], json!([]));
    let s = &list["scenarios"][0];
    assert_eq!(s["tags"], json!(["a"]));
    assert_eq!(s["steps"], json!(["One", "Two"]));
    assert_eq!(s["goal"], "G");
    assert_eq!(s["expected"], "E");
}

#[test]
fn scenarios_are_listed_by_name_without_regard_to_case() {
    let mut f = fixture();
    for name in ["banana", "Apple", "cherry", "apple pie"] {
        f.result("saveScenario", input(name));
    }
    let list = f.result("scenarios", json!({}));
    assert_eq!(names(&list), ["Apple", "apple pie", "banana", "cherry"]);
}

#[test]
fn the_last_result_comes_from_the_newest_run_of_the_scenario() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    f.result("saveScenario", input("Other"));
    let list = f.result("scenarios", json!({}));
    assert_eq!(list["scenarios"][0]["last"], Value::Null);
    let old = f.begin();
    f.report(&old, "A");
    f.report(&old, "B");
    f.clock.set(1_500_000);
    f.tool("end_run", json!({ "runId": old, "state": "failed" }));
    let list = f.result("scenarios", json!({}));
    let last = &list["scenarios"][1]["last"];
    assert_eq!(last["runId"], json!(old));
    assert_eq!(last["state"], "failed");
    assert_eq!(last["findingCount"], 2);
    assert_eq!(last["endedAt"], 1_500_000);
    assert_eq!(last["startedAt"], 1_001_000);
    let newer = f.begin();
    let list = f.result("scenarios", json!({}));
    let last = &list["scenarios"][1]["last"];
    assert_eq!(
        (last["runId"].as_str(), last["state"].as_str()),
        (Some(newer.as_str()), Some("running"))
    );
    assert_eq!(last["findingCount"], 0);
    assert_eq!(list["scenarios"][0]["last"], Value::Null);
}

#[test]
fn the_tools_are_the_eleven_of_the_contract_and_the_agent_cannot_rename() {
    let mut f = fixture();
    let listed = f.result("tools/list", json!({}));
    let tools = listed["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 11);
    for tool in tools {
        let schema = &tool["inputSchema"];
        assert_eq!(schema["additionalProperties"], false, "{}", tool["name"]);
        for key in schema["required"].as_array().unwrap() {
            assert!(
                schema["properties"].get(key.as_str().unwrap()).is_some(),
                "{} {key}",
                tool["name"]
            );
        }
        assert!(!tool["description"].as_str().unwrap().is_empty());
    }
    let save = tools.iter().find(|t| t["name"] == "save_scenario").unwrap();
    assert!(save["inputSchema"]["properties"].get("id").is_none());
    f.tool("save_scenario", input("Checkout"));
    let why = f.call("save_scenario", input("CHECKOUT!")).unwrap_err();
    assert!(why.contains("already has the id checkout"), "{why}");
    assert_eq!(
        f.tool("list_scenarios", json!({}))["scenarios"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
