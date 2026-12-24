// Scenarios in folders: nested reads, ids, moves with their history, folder operations. A child of
// plugin_tests.rs, which holds the fixture.
use super::*;

fn input(name: &str, dir: Option<&str>) -> Value {
    let mut a = json!({
        "name": name, "script": "dev", "tags": [], "goal": "A goal",
        "steps": ["One"], "expected": "It works",
    });
    if let Some(dir) = dir {
        a["dir"] = json!(dir);
    }
    a
}

fn ids(list: &Value) -> Vec<String> {
    let all = list["scenarios"].as_array().unwrap();
    all.iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect()
}

fn path(f: &Fixture, rel: &str) -> std::path::PathBuf {
    f.qa_dir().join("scenarios").join(rel)
}

#[test]
fn a_scenario_saved_in_a_folder_is_listed_with_its_dir() {
    let mut f = fixture();
    let saved = f.result("saveScenario", input("Sign in", Some("auth/login")));
    assert_eq!(
        (saved["id"].as_str(), saved["dir"].as_str()),
        (Some("auth/login/sign-in"), Some("auth/login"))
    );
    assert!(path(&f, "auth/login/sign-in.md").exists());
    f.result("saveScenario", input("Top", None));
    f.result("saveScenario", input("Beta", Some("auth")));
    f.result("saveScenario", input("Alpha", Some("zzz")));
    std::fs::create_dir_all(path(&f, "empty/deeper")).unwrap();
    let list = f.result("scenarios", json!({}));
    assert_eq!(
        ids(&list),
        ["top", "auth/beta", "auth/login/sign-in", "zzz/alpha"]
    );
    assert_eq!(list["scenarios"][0]["dir"], "");
    assert_eq!(
        list["dirs"],
        json!(["auth", "auth/login", "empty", "empty/deeper", "zzz"])
    );
    assert_eq!(list["problems"], json!([]));
    let again = f.tool("list_scenarios", json!({}));
    assert_eq!(again["dirs"], list["dirs"]);
}

#[test]
fn bad_files_and_folders_anywhere_are_problems_not_failures() {
    let mut f = fixture();
    f.result("saveScenario", input("Fine", Some("ok")));
    let scenarios = f.qa_dir().join("scenarios");
    std::fs::create_dir_all(scenarios.join("ok/Bad Folder")).unwrap();
    std::fs::write(scenarios.join("ok/Bad Folder/x.md"), "x").unwrap();
    std::fs::write(scenarios.join("ok/Bad Name.md"), "x").unwrap();
    std::fs::write(scenarios.join("ok/broken.md"), "no front matter").unwrap();
    std::fs::write(scenarios.join("ok/notes.txt"), "ignored").unwrap();
    let deep = "1/2/3/4/5/6/7/8";
    std::fs::create_dir_all(scenarios.join(deep)).unwrap();
    std::fs::write(scenarios.join(deep).join("x.md"), "x").unwrap();
    let list = f.result("scenarios", json!({}));
    assert_eq!(ids(&list), ["ok/fine"]);
    let problems: Vec<(&str, &str)> = list["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["file"].as_str().unwrap(), p["problem"].as_str().unwrap()))
        .collect();
    let files: Vec<&str> = problems.iter().map(|p| p.0).collect();
    assert_eq!(
        files,
        [
            ".papote/qa/scenarios/1/2/3/4/5/6/7/8",
            ".papote/qa/scenarios/ok/Bad Folder",
            ".papote/qa/scenarios/ok/Bad Name.md",
            ".papote/qa/scenarios/ok/broken.md",
        ]
    );
    assert!(problems[0].1.contains("too deep"), "{problems:?}");
    assert!(problems[3].1.contains("front matter"), "{problems:?}");
    assert!(
        !list["dirs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d == "ok/Bad Folder")
    );
}

#[test]
fn ids_that_escape_or_go_too_deep_are_refused() {
    let mut f = fixture();
    for dir in [
        "..",
        "../x",
        "a/../b",
        "/abs",
        "C:/x",
        "a\\b",
        "a//b",
        "a/",
        "1/2/3/4/5/6/7/8",
    ] {
        let why = f.error("saveScenario", input("Sign in", Some(dir)));
        assert!(why.contains("not a scenario folder"), "{dir}: {why}");
    }
    assert!(
        f.call("save_scenario", input("Sign in", Some("../x")))
            .is_err()
    );
    assert!(
        f.error("deleteScenario", json!({ "id": "../sign-in" }))
            .contains("not a scenario id")
    );
    assert!(
        f.error("createRun", json!({ "scenario": "a/../sign-in" }))
            .contains("not a scenario id")
    );
    assert!(!f.qa_dir().join("sign-in.md").exists());
    let ok = f.result("saveScenario", input("Sign in", Some("1/2/3/4/5/6/7")));
    assert_eq!(ok["id"], "1/2/3/4/5/6/7/sign-in");
}

#[test]
fn an_edit_stays_in_its_folder_unless_it_names_another() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in", Some("auth")));
    let mut edit = input("Log in", None);
    edit["id"] = json!("auth/sign-in");
    assert_eq!(f.result("saveScenario", edit.clone())["id"], "auth/log-in");
    edit["id"] = json!("auth/log-in");
    edit["dir"] = json!("");
    assert_eq!(f.result("saveScenario", edit)["id"], "log-in");
    assert!(!path(&f, "auth/log-in.md").exists());
}

#[test]
fn moving_a_scenario_changes_its_id_and_its_history_follows() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in", None));
    f.result("saveScenario", input("Other", None));
    let run = f.begin();
    f.report(&run, "A bug");
    let mut other = run_args();
    other["scenario"] = json!("other");
    let theirs = f.tool("begin_run", other)["runId"]
        .as_str()
        .unwrap()
        .to_owned();
    f.events();
    let moved = f.result(
        "moveScenario",
        json!({ "id": "sign-in", "dir": "auth/login" }),
    );
    assert_eq!(moved["id"], "auth/login/sign-in");
    assert_eq!(f.events(), 1);
    assert!(!path(&f, "sign-in.md").exists() && path(&f, "auth/login/sign-in.md").exists());
    assert_eq!(
        f.file(&format!("runs/{run}/run.json"))["scenario"],
        "auth/login/sign-in"
    );
    assert_eq!(
        f.file(&format!("runs/{theirs}/run.json"))["scenario"],
        "other"
    );
    let runs = f.result("runs", json!({ "scenario": "auth/login/sign-in" }));
    assert_eq!(runs["runs"].as_array().unwrap().len(), 1);
    assert_eq!(runs["runs"][0]["findingCount"], 1);
    let list = f.result("scenarios", json!({}));
    let row = list["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "auth/login/sign-in")
        .unwrap();
    assert_eq!(row["last"]["runId"], json!(run));
    // Rename only, in its folder; then to the top with another name.
    let renamed = f.result(
        "moveScenario",
        json!({ "id": "auth/login/sign-in", "name": "Log in" }),
    );
    assert_eq!(renamed["id"], "auth/login/log-in");
    assert_eq!(renamed["name"], "Log in");
    let both = f.result(
        "moveScenario",
        json!({ "id": "auth/login/log-in", "dir": "", "name": "Enter" }),
    );
    assert_eq!(both["id"], "enter");
    assert_eq!(f.file(&format!("runs/{run}/run.json"))["scenario"], "enter");
}

#[test]
fn a_refused_move_changes_nothing() {
    let mut f = fixture();
    f.result("saveScenario", input("Sign in", None));
    f.result("saveScenario", input("Sign in", Some("auth")));
    let run = f.begin();
    f.events();
    let why = f.error("moveScenario", json!({ "id": "sign-in", "dir": "auth" }));
    assert!(why.contains("already has the id auth/sign-in"), "{why}");
    for (args, needle) in [
        (
            json!({ "id": "sign-in", "dir": "../x" }),
            "not a scenario folder",
        ),
        (
            json!({ "id": "sign-in", "dir": "a\\b" }),
            "not a scenario folder",
        ),
        (
            json!({ "id": "sign-in", "dir": "1/2/3/4/5/6/7/8" }),
            "not a scenario folder",
        ),
        (json!({ "id": "nope", "dir": "x" }), "No scenario"),
        (json!({ "id": "sign-in" }), "give dir"),
        (json!({ "id": "sign-in", "name": "!!" }), "letter or digit"),
    ] {
        let why = f.error("moveScenario", args.clone());
        assert!(why.contains(needle), "{args}: {why}");
    }
    assert_eq!(f.events(), 0);
    assert!(path(&f, "sign-in.md").exists());
    assert_eq!(
        f.file(&format!("runs/{run}/run.json"))["scenario"],
        "sign-in"
    );
    // A move to where it is already changes nothing.
    f.result("moveScenario", json!({ "id": "sign-in", "dir": "" }));
    assert_eq!(f.events(), 0);
    let by_tool = f.tool("move_scenario", json!({ "id": "sign-in", "dir": "tools" }));
    assert_eq!(by_tool["id"], "tools/sign-in");
}

#[test]
fn folders_are_created_renamed_and_deleted_and_the_runs_follow() {
    let mut f = fixture();
    assert_eq!(
        f.result("createScenarioDir", json!({ "dir": "auth/login" })),
        json!({ "dir": "auth/login" })
    );
    assert_eq!(f.events(), 1);
    assert!(
        f.error("createScenarioDir", json!({ "dir": "auth/login" }))
            .contains("exists")
    );
    assert!(
        f.error("createScenarioDir", json!({ "dir": "../up" }))
            .contains("not a scenario folder")
    );
    assert_eq!(
        f.result("scenarios", json!({}))["dirs"],
        json!(["auth", "auth/login"])
    );
    f.result("saveScenario", input("Sign in", Some("auth/login")));
    f.result("saveScenario", input("Sign up", Some("authentic")));
    let (mut a, mut b) = (run_args(), run_args());
    a["scenario"] = json!("auth/login/sign-in");
    b["scenario"] = json!("authentic/sign-up");
    let mine = f.tool("begin_run", a)["runId"].as_str().unwrap().to_owned();
    let others = f.tool("begin_run", b)["runId"].as_str().unwrap().to_owned();
    let why = f.error("deleteScenarioDir", json!({ "dir": "auth" }));
    assert!(why.contains("not empty"), "{why}");
    assert!(
        f.error("deleteScenarioDir", json!({ "dir": "auth/login" }))
            .contains("not empty")
    );
    f.events();
    assert_eq!(
        f.result(
            "renameScenarioDir",
            json!({ "dir": "auth", "to": "access" })
        ),
        json!({ "dir": "access" })
    );
    assert_eq!(f.events(), 1);
    assert!(path(&f, "access/login/sign-in.md").exists() && !path(&f, "auth").exists());
    assert_eq!(
        f.file(&format!("runs/{mine}/run.json"))["scenario"],
        "access/login/sign-in"
    );
    // `authentic` begins like `auth` but is another folder.
    assert_eq!(
        f.file(&format!("runs/{others}/run.json"))["scenario"],
        "authentic/sign-up"
    );
    let why = f.error(
        "renameScenarioDir",
        json!({ "dir": "access", "to": "authentic" }),
    );
    assert!(why.contains("exists"), "{why}");
    let why = f.error(
        "renameScenarioDir",
        json!({ "dir": "access", "to": "access/in" }),
    );
    assert!(why.contains("itself"), "{why}");
    f.result(
        "moveScenario",
        json!({ "id": "access/login/sign-in", "dir": "" }),
    );
    f.result("deleteScenarioDir", json!({ "dir": "access/login" }));
    f.result("deleteScenarioDir", json!({ "dir": "access" }));
    assert_eq!(f.events(), 3);
    assert!(!path(&f, "access").exists());
}
