// Tasks within the core's 20,000 characters whatever the batch or the scenario: a large batch is
// read with qa.read_batch page by page, a long scenario with qa.read_scenario in parts, and no
// answer is ever cut by the core (30,000 characters). A child of plugin_tests.rs.
use super::*;
use crate::prompt::MAX_TASK;
use crate::scenario::Scenario;

/// What the core keeps of a plugin tool's answer (crates/papote-core/src/plugin/mcp.rs).
const CORE_CUT: usize = 30_000;

fn write(f: &Fixture, id: &str, text: &str) {
    let path = f.qa_dir().join(format!("scenarios/{id}.md"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn plain(name: &str, script: &str, tags: &str) -> String {
    format!(
        "---\nname: {name}\nscript: {script}\ntags: [{tags}]\n---\n## Goal\nG\n## Steps\n1. Open\n## Expected\nE\n"
    )
}

/// A tool's raw answer, as the core gets it: its text and whether it is an error.
fn raw(f: &mut Fixture, name: &str, arguments: Value) -> (String, bool) {
    let r = f.result(
        "tools/call",
        json!({ "name": name, "arguments": arguments, "_meta": {} }),
    );
    let text = r["content"][0]["text"].as_str().unwrap().to_owned();
    (text, r["isError"] == true)
}

fn batch_of(f: &Fixture, made: &Value) -> String {
    let first = made["runIds"][0].as_str().unwrap();
    f.file(&format!("runs/{first}/run.json"))["batch"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Every entry of the batch, page after page; each page's answer is checked for its size.
fn read_all(f: &mut Fixture, batch: &str) -> Vec<Value> {
    let mut entries = Vec::new();
    let mut args = json!({ "batch": batch });
    loop {
        let (text, error) = raw(f, "read_batch", args.clone());
        assert!(!error, "{text}");
        assert!(text.chars().count() < CORE_CUT, "{}", text.chars().count());
        let page: Value = serde_json::from_str(&text).unwrap();
        let scenarios = page["scenarios"].as_array().unwrap();
        assert!(!scenarios.is_empty());
        entries.extend(scenarios.iter().cloned());
        if page["next"].is_null() {
            return entries;
        }
        args["from"] = page["next"].clone();
    }
}

fn column(entries: &[Value], key: &str) -> Vec<String> {
    entries
        .iter()
        .map(|e| e[key].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn five_hundred_long_scenarios_make_a_bounded_task_and_read_batch_pages_every_one_in_order() {
    let mut f = fixture();
    let dirs: Vec<String> = (0..7).map(|j| format!("d{j}{}", "x".repeat(58))).collect();
    let dir = dirs.join("/");
    let tags: Vec<String> = (0..10).map(|k| format!("t{k}{}", "g".repeat(28))).collect();
    let script = |i: usize| format!("script-{i:03}-{}", "s".repeat(49));
    let mut ids = Vec::new();
    for i in 0..500 {
        let name = format!("s{i:03} {}", "n".repeat(115));
        let id = format!("{dir}/s{i:03}-{}", "n".repeat(55));
        write(&f, &id, &plain(&name, &script(i), &tags.join(", ")));
        ids.push(id);
    }
    ids.reverse();
    let made = f.result("createBatch", json!({ "scenarios": ids }));
    let task = made["task"].as_str().unwrap();
    assert!(task.chars().count() <= MAX_TASK, "{}", task.chars().count());
    let batch = batch_of(&f, &made);
    assert!(task.contains(&batch) && task.contains("qa.read_batch"));
    assert!(
        !task.contains("script-0") && !task.contains("s499"),
        "{task}"
    );
    let entries = read_all(&mut f, &batch);
    let run_ids: Vec<String> = made["runIds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(column(&entries, "runId"), run_ids);
    assert_eq!(column(&entries, "scenario"), ids);
    let positions: Vec<u64> = entries
        .iter()
        .map(|e| e["position"].as_u64().unwrap())
        .collect();
    assert_eq!(positions, (1..=500).collect::<Vec<u64>>());
    assert_eq!(entries[0]["script"], json!(script(499)));
    assert_eq!(entries[0]["tags"], json!(tags));
    assert_eq!(entries[0]["state"], "pending");
}

#[test]
fn a_batch_of_150_short_scenarios_names_the_batch_instead_of_listing_it() {
    let mut f = fixture();
    let ids: Vec<String> = (0..150).map(|i| format!("page-{i}")).collect();
    for (i, id) in ids.iter().enumerate() {
        write(&f, id, &plain(&format!("Page {i}"), "dev", "smoke"));
    }
    let made = f.result("createBatch", json!({ "scenarios": ids }));
    let task = made["task"].as_str().unwrap();
    assert!(task.chars().count() <= MAX_TASK);
    let batch = batch_of(&f, &made);
    for part in [
        "150",
        batch.as_str(),
        "qa.read_batch",
        "until next is null",
        "every scenario",
        "qa.begin_run",
        "qa.end_run",
    ] {
        assert!(task.contains(part), "{part:?} is missing in\n{task}");
    }
    for part in super::tester_agent_tests::WAITING {
        assert!(task.contains(part), "{part:?} is missing in\n{task}");
    }
    let entries = read_all(&mut f, &batch);
    assert_eq!(column(&entries, "scenario"), ids);
}

#[test]
fn two_scenarios_are_still_listed_in_the_task() {
    let mut f = fixture();
    f.ensure_scenario();
    write(&f, "page-0", &plain("Page 0", "dev", ""));
    let made = f.result("createBatch", json!({ "scenarios": ["sign-in", "page-0"] }));
    let task = made["task"].as_str().unwrap();
    for run in made["runIds"].as_array().unwrap() {
        assert!(task.contains(&format!("Run id: {}", run.as_str().unwrap())));
    }
    assert!(task.contains("Scenario id: page-0") && !task.contains("qa.read_batch"));
}

#[test]
fn read_batch_follows_a_moved_scenario_and_lists_a_deleted_one() {
    let mut f = fixture();
    let ids: Vec<String> = (0..3).map(|i| format!("page-{i}")).collect();
    for (i, id) in ids.iter().enumerate() {
        write(&f, id, &plain(&format!("Page {i}"), "dev", ""));
    }
    let made = f.result("createBatch", json!({ "scenarios": ids }));
    let batch = batch_of(&f, &made);
    f.tool("move_scenario", json!({ "id": "page-1", "name": "Moved" }));
    f.result("deleteScenario", json!({ "id": "page-2" }));
    let entries = read_all(&mut f, &batch);
    assert_eq!(column(&entries, "scenario"), ["page-0", "moved", "page-2"]);
    assert_eq!(entries[1]["name"], "Moved");
    let note = entries[2]["note"].as_str().unwrap_or_default();
    assert!(note.contains("no longer exists"), "{}", entries[2]);
    assert_eq!(entries[2]["name"], "Page 2");
}

#[test]
fn read_batch_refuses_an_unknown_batch_and_a_bad_from() {
    let mut f = fixture();
    let ids: Vec<String> = (0..2).map(|i| format!("page-{i}")).collect();
    for (i, id) in ids.iter().enumerate() {
        write(&f, id, &plain(&format!("Page {i}"), "dev", ""));
    }
    let made = f.result("createBatch", json!({ "scenarios": ids }));
    let batch = batch_of(&f, &made);
    let cases = [
        (
            json!({ "batch": "b999zz" }),
            "No run belongs to the batch b999zz",
        ),
        (json!({ "batch": "../x" }), "not a batch id"),
        (json!({}), "batch"),
        (json!({ "batch": batch, "from": 0 }), "from"),
        (json!({ "batch": batch, "from": 3 }), "past the end"),
        (json!({ "batch": batch, "from": "1" }), "from"),
        (json!({ "batch": batch, "x": 1 }), "unknown argument"),
    ];
    for (args, why) in cases {
        let error = f.call("read_batch", args.clone()).unwrap_err();
        assert!(error.contains(why), "{args}: {error}");
    }
    let second = f.tool("read_batch", json!({ "batch": batch, "from": 2 }));
    assert_eq!(second["scenarios"][0]["scenario"], "page-1");
    assert_eq!(second["total"], 2);
    assert!(second["next"].is_null());
}

/// The whole file text of scenario `id`, joined from read_scenario's parts, each part checked.
fn read_in_parts(f: &mut Fixture, id: &str) -> String {
    let mut text = String::new();
    let mut args = json!({ "id": id });
    loop {
        let (answer, error) = raw(f, "read_scenario", args.clone());
        assert!(!error, "{answer}");
        assert!(
            answer.chars().count() <= 20_500,
            "{}",
            answer.chars().count()
        );
        let part: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(part["from"].as_u64(), Some(text.chars().count() as u64));
        text.push_str(part["text"].as_str().expect("a part"));
        if part["next"].is_null() {
            assert_eq!(part["length"].as_u64(), Some(text.chars().count() as u64));
            return text;
        }
        args["from"] = part["next"].clone();
    }
}

fn rendered(f: &Fixture, id: &str) -> String {
    let text = std::fs::read_to_string(f.qa_dir().join(format!("scenarios/{id}.md"))).unwrap();
    Scenario::parse(id, &text).unwrap().render()
}

#[test]
fn a_long_scenario_is_never_cut_and_is_read_in_parts() {
    let mut f = fixture();
    let steps: String = (1..=50)
        .map(|i| format!("{i}. {i:02}{}\n", "x".repeat(498)))
        .collect();
    let text = format!(
        "---\nname: Long\nscript: dev\n---\n## Goal\n{}\n## Steps\n{steps}## Expected\n{}\n",
        "g".repeat(4000),
        "e".repeat(4000)
    );
    write(&f, "long", &text);
    let made = f.result("createRun", json!({ "scenario": "long" }));
    let task = made["task"].as_str().unwrap();
    assert!(task.chars().count() <= MAX_TASK);
    assert!(
        !task.contains("left out") && !task.contains("xxxxxxxxxx"),
        "{task}"
    );
    assert!(task.contains("qa.read_scenario") && task.contains("\"long\""));
    assert_eq!(read_in_parts(&mut f, "long"), rendered(&f, "long"));
}

#[test]
fn a_huge_hand_written_scenario_is_read_whole_and_begin_run_stays_bounded() {
    let mut f = fixture();
    let name = format!("Nom {}", "é日".repeat(2500));
    let goal: String = (0..5000)
        .map(|i| format!("ligne {i:04} « été » \"q\" \\ \t日本\n"))
        .collect();
    assert!(goal.chars().count() >= 100_000);
    let text = format!(
        "---\nname: {name}\nscript: dev\ntags: [{}]\n---\n## Goal\n{goal}## Steps\n1. Ouvrir\n## Expected\nRien\n",
        "t".repeat(500)
    );
    write(&f, "huge", &text);
    let made = f.result("createRun", json!({ "scenario": "huge" }));
    let task = made["task"].as_str().unwrap();
    assert!(task.chars().count() <= MAX_TASK);
    assert!(task.contains("Nom é日") && task.contains('…') && !task.contains(&name));
    assert!(task.contains("qa.read_scenario"));
    assert_eq!(read_in_parts(&mut f, "huge"), rendered(&f, "huge"));
    let run = made["runId"].as_str().unwrap();
    let (answer, error) = raw(
        &mut f,
        "begin_run",
        json!({ "runId": run, "branch": "dev" }),
    );
    assert!(
        !error && answer.chars().count() <= 20_500,
        "{}",
        answer.len()
    );
    let begun: Value = serde_json::from_str(&answer).unwrap();
    let said = begun["scenario"].as_str().unwrap_or_default();
    assert!(said.contains("qa.read_scenario"), "{}", begun["scenario"]);
    // A label is shortened with a visible `…` in a batch's entry.
    f.ensure_scenario();
    let made = f.result("createBatch", json!({ "scenarios": ["huge", "sign-in"] }));
    let batch = batch_of(&f, &made);
    let entries = read_all(&mut f, &batch);
    let shown = entries[0]["name"].as_str().unwrap();
    assert!(
        shown.ends_with('…') && shown.chars().count() < 200,
        "{shown}"
    );
    let why = f
        .call("read_scenario", json!({ "id": "huge", "from": 10_000_000 }))
        .unwrap_err();
    assert!(why.contains("from"), "{why}");
}

#[test]
fn a_scenario_edited_between_two_parts_answers_another_version() {
    let mut f = fixture();
    let text = |c: &str| {
        format!(
            "---\nname: Long\nscript: dev\n---\n## Goal\n{}\n## Steps\n1. Open\n## Expected\nE\n",
            c.repeat(30_000)
        )
    };
    write(&f, "long", &text("a"));
    let first = f.tool("read_scenario", json!({ "id": "long" }));
    let version = first["version"].as_str().expect("a version").to_owned();
    assert!(version.len() <= 16 && first["next"].is_u64(), "{version}");
    let again = f.tool(
        "read_scenario",
        json!({ "id": "long", "from": first["next"] }),
    );
    assert_eq!(
        again["version"],
        json!(version),
        "the same text, the same version"
    );
    write(&f, "long", &text("b"));
    let edited = f.tool(
        "read_scenario",
        json!({ "id": "long", "from": first["next"] }),
    );
    assert!(edited["version"].is_string(), "{}", edited["version"]);
    assert_ne!(edited["version"], json!(version), "an edit changes it");
    let listed = f.result("tools/list", json!({}));
    let tools = listed["tools"].as_array().unwrap();
    let read = tools.iter().find(|t| t["name"] == "read_scenario").unwrap();
    let said = read["description"].as_str().unwrap();
    assert!(
        said.contains("version") && said.contains("from 0"),
        "{said}"
    );
}
