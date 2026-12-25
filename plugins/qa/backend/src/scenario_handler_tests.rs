// The scenarios' handlers and tools: a child of plugin_tests.rs, which holds the fixture.
use super::*;

fn input(name: &str) -> Value {
    json!({
        "name": name, "script": "dev", "tags": ["auth"], "goal": "A goal",
        "steps": ["One", "Two"], "expected": "It works",
    })
}

fn ids(list: &Value) -> Vec<String> {
    let all = list["scenarios"].as_array().unwrap();
    all.iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_scenario_is_saved_as_a_file_and_listed_by_name() {
    let mut f = fixture();
    assert_eq!(
        f.result("scenarios", json!({})),
        json!({ "scenarios": [], "problems": [], "dirs": [] })
    );
    let saved = f.result("saveScenario", input("Sign in"));
    assert_eq!(
        saved,
        json!({ "id": "sign-in", "dir": "", "name": "Sign in", "script": "dev", "tags": ["auth"], "goal": "A goal", "steps": ["One", "Two"], "expected": "It works", "proposed": false })
    );
    assert_eq!(f.events(), 1);
    let text = std::fs::read_to_string(f.qa_dir().join("scenarios/sign-in.md")).unwrap();
    assert_eq!(
        text,
        "---\nname: Sign in\nscript: dev\ntags: [auth]\n---\n## Goal\nA goal\n## Steps\n1. One\n2. Two\n## Expected\nIt works\n"
    );
    f.result("saveScenario", input("another one"));
    f.result("saveScenario", input("Zebra"));
    let list = f.result("scenarios", json!({}));
    assert_eq!(ids(&list), ["another-one", "sign-in", "zebra"]);
    assert_eq!(list["scenarios"][1]["last"], Value::Null);
}

#[test]
fn a_new_scenario_never_takes_the_id_of_another() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    let why = f.error("saveScenario", input("sign   IN!"));
    assert!(why.contains("already has the id sign-in"), "{why}");
    assert!(
        f.error("saveScenario", input("!!!"))
            .contains("letter or digit")
    );
    assert!(!f.error("saveScenario", json!({ "name": "x" })).is_empty());
}

#[test]
fn a_scenario_is_edited_and_renamed_with_its_runs() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    f.result("saveScenario", input("Other"));
    let run = f.begin();
    let mut edit = input("Sign in");
    edit["id"] = json!("sign-in");
    edit["goal"] = json!("New goal");
    assert_eq!(f.result("saveScenario", edit)["goal"], "New goal");
    let mut rename = input("Log in");
    rename["id"] = json!("sign-in");
    assert_eq!(f.result("saveScenario", rename)["id"], "log-in");
    assert!(!f.qa_dir().join("scenarios/sign-in.md").exists());
    let list = f.result("scenarios", json!({}));
    assert_eq!(ids(&list), ["log-in", "other"]);
    assert_eq!(list["scenarios"][0]["last"]["runId"], json!(run));
    let mut clash = input("Other");
    clash["id"] = json!("log-in");
    assert!(
        f.error("saveScenario", clash)
            .contains("already has the id other")
    );
    let mut gone = input("Gone");
    gone["id"] = json!("nothing");
    assert!(
        f.error("saveScenario", gone)
            .contains("No scenario has the id nothing")
    );
}

#[test]
fn deleting_a_scenario_keeps_its_runs() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    let run = f.begin();
    f.report(&run, "A problem");
    f.events();
    assert_eq!(
        f.result("deleteScenario", json!({ "id": "sign-in" })),
        json!({})
    );
    assert_eq!(f.events(), 1);
    assert_eq!(f.result("scenarios", json!({}))["scenarios"], json!([]));
    assert_eq!(
        f.result("runs", json!({}))["runs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        f.tool("list_findings", json!({}))["findings"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        f.error("deleteScenario", json!({ "id": "../x" }))
            .contains("not a scenario id")
    );
}

#[test]
fn the_list_shows_the_last_result_and_the_files_it_cannot_read() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in"));
    let first = f.begin();
    f.report(&first, "A problem");
    f.clock.set(1_500_000);
    f.tool("end_run", json!({ "runId": first, "state": "done" }));
    let second = f.begin();
    let dir = f.qa_dir().join("scenarios");
    std::fs::write(dir.join("broken.md"), "no front matter").unwrap();
    std::fs::write(dir.join("Bad Name.md"), "x").unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    let list = f.result("scenarios", json!({}));
    let last = &list["scenarios"][0]["last"];
    assert_eq!(last["runId"], json!(second));
    assert_eq!(last["state"], "running");
    assert_eq!(last["findingCount"], 0);
    assert!(last.get("endedAt").is_none());
    let problems = list["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 2);
    assert_eq!(problems[0]["file"], ".papote/qa/scenarios/Bad Name.md");
    assert_eq!(problems[1]["file"], ".papote/qa/scenarios/broken.md");
    assert!(
        problems[1]["problem"]
            .as_str()
            .unwrap()
            .contains("front matter")
    );
}

#[test]
fn the_agent_proposes_a_scenario_until_the_person_saves_it() {
    let mut f = fixture();
    let listed = f.tool("list_scenarios", json!({}));
    assert_eq!(
        listed,
        json!({ "scenarios": [], "problems": [], "dirs": [] })
    );
    let proposed = f.tool("save_scenario", input("Checkout"));
    assert_eq!(proposed["proposed"], true);
    let text = std::fs::read_to_string(f.qa_dir().join("scenarios/checkout.md")).unwrap();
    assert!(text.contains("proposedBy: agent\n"), "{text}");
    assert_eq!(
        f.tool("list_scenarios", json!({}))["scenarios"][0]["proposed"],
        true
    );
    let why = f.call("save_scenario", input("checkout")).unwrap_err();
    assert!(why.contains("already has the id checkout"), "{why}");
    let mut with_id = input("Other");
    with_id["id"] = json!("checkout");
    assert!(
        f.call("save_scenario", with_id)
            .unwrap_err()
            .contains("unknown argument")
    );
    let mut saved = input("Checkout");
    saved["id"] = json!("checkout");
    assert_eq!(f.result("saveScenario", saved)["proposed"], false);
    let text = std::fs::read_to_string(f.qa_dir().join("scenarios/checkout.md")).unwrap();
    assert!(!text.contains("proposedBy"), "{text}");
}

#[test]
fn an_image_is_answered_as_base64_and_nothing_else_is() {
    let mut f = fixture();
    let runs = f.qa_dir().join("runs/r1a");
    std::fs::create_dir_all(&runs).unwrap();
    std::fs::write(runs.join("shot.PNG"), b"foo").unwrap();
    std::fs::write(runs.join("notes.txt"), b"foo").unwrap();
    std::fs::write(runs.join("big.png"), vec![0u8; 2_621_441]).unwrap();
    std::fs::write(runs.join("edge.gif"), vec![0u8; 2_621_440]).unwrap();
    let image = f.result("evidence", json!({ "path": "runs/r1a/shot.PNG" }));
    assert_eq!(image, json!({ "mime": "image/png", "data": "Zm9v" }));
    assert_eq!(
        f.result("evidence", json!({ "path": "runs/r1a/edge.gif" }))["mime"],
        "image/gif"
    );
    let cases = [
        ("runs/r1a/notes.txt", "not an image"),
        ("runs/r1a/big.png", "2621441 bytes"),
        ("runs/r1a/none.png", "does not exist"),
        ("../x.png", "evidence path"),
        ("/etc/a.png", "evidence path"),
    ];
    for (path, why) in cases {
        let error = f.error("evidence", json!({ "path": path }));
        assert!(error.contains(why), "{path}: {error}");
    }
}
