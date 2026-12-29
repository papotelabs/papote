// The agent file `agents/tester.md` and the delegation text of a batch: a child waiting for the
// person's answer (`needs-you`) is still at work, and a known problem that still happens is
// reported. A child of plugin_tests.rs, which holds the fixture.
use super::*;

const TESTER: &str = include_str!("../../agents/tester.md");

/// The front matter and the body of the agent file (a Windows checkout may have CRLF endings).
fn parts() -> (String, String) {
    let text = TESTER.replace("\r\n", "\n");
    let rest = text.strip_prefix("---\n").expect("front matter");
    let (front, body) = rest.split_once("\n---\n").expect("closed front matter");
    (front.to_owned(), body.to_owned())
}

/// The section of the body under `## <title>`, up to the next one.
fn section(title: &str) -> String {
    let (_, body) = parts();
    let start = body.find(&format!("## {title}\n")).expect(title);
    let rest = &body[start + 3..];
    rest.find("\n## ")
        .map_or(rest, |end| &rest[..end])
        .to_owned()
}

fn batch_of_four(f: &mut Fixture) -> String {
    f.ensure_scenario();
    for i in 0..3 {
        let text = format!("---\nname: Page {i}\nscript: dev\n---\n## Steps\n1. Open\n");
        std::fs::write(f.qa_dir().join(format!("scenarios/page-{i}.md")), text).unwrap();
    }
    let ids = json!(["sign-in", "page-0", "page-1", "page-2"]);
    let made = f.result("createBatch", json!({ "scenarios": ids }));
    made["task"].as_str().unwrap().to_owned()
}

/// What a text that hands scenarios to children must say about waiting for them.
pub(super) const WAITING: [&str; 7] = [
    "needs-you",
    "still at work",
    "once per wait",
    "runner.read_run",
    "timeoutS 10",
    "papote.stop_conversation",
    "stopped, not failed",
];

#[test]
fn the_front_matter_is_valid_and_lists_the_tools_to_wait_and_to_stop_children() {
    let (front, _) = parts();
    for line in front.lines() {
        let (key, value) = line.split_once(": ").expect(line);
        let quoted = value.starts_with('"') || value.starts_with('[');
        assert!(
            quoted || !value.contains(": "),
            "{key}: a value holding `: ` is quoted"
        );
    }
    let tools = front.lines().find(|l| l.starts_with("tools:")).unwrap();
    for tool in [
        "papote.call_agent",
        "papote.wait_conversation",
        "papote.stop_conversation",
        "runner.read_run",
    ] {
        assert!(tools.contains(tool), "{tool} in {tools}");
    }
}

#[test]
fn a_child_waiting_for_the_person_is_still_at_work_and_cleanup_waits_for_it() {
    let text = section("A large batch");
    for part in [
        "`working`",
        "`needs-you`",
        "still at work",
        "once per wait",
        "`runner.read_run`",
        "`timeoutS: 10`",
        "`papote.stop_conversation`",
        "`stopped`, not `failed`",
        "your-turn",
        "stopped on purpose",
    ] {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
}

#[test]
fn the_tester_waits_long_and_ends_what_a_child_left_as_the_batch_text_says() {
    let text = section("A large batch");
    for part in [
        "`timeoutSeconds`",
        "600",
        "only when every child left is `needs-you`",
        "Runner tab",
        "`qa.read_batch`",
        "`state`",
        "only `pending` or `running` ones are left",
        "last message",
        "Begin a leftover `pending` one first",
        "`qa.end_run` refuses a pending run",
        "`failed` with the reason",
        "when its child finished without ending it",
        "`stopped` when a cap or a stop on purpose ended the child",
    ] {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
}

#[test]
fn the_tester_starts_a_scenario_again_when_its_version_changes_between_parts() {
    let steps = section("Steps");
    for part in ["`version`", "from 0"] {
        assert!(steps.contains(part), "{part:?} is missing in\n{steps}");
    }
}

#[test]
fn the_batch_task_keeps_children_that_wait_for_the_person_at_work() {
    let mut f = fixture();
    let task = batch_of_four(&mut f);
    for part in WAITING {
        assert!(task.contains(part), "{part:?} is missing in\n{task}");
    }
    assert!(task.contains("stop the app yourself"));
}

#[test]
fn the_tester_reports_a_known_problem_that_still_happens() {
    let (_, body) = parts();
    assert!(!body.contains("so you report nothing twice"), "{body}");
    assert!(!body.contains("is fine: move on"), "{body}");
    let steps = section("Steps");
    for part in ["exactly the same title", "known: true", "marked as failing"] {
        assert!(steps.contains(part), "{part:?} is missing in\n{steps}");
    }
    assert!(
        section("Summary").contains("known"),
        "{}",
        section("Summary")
    );
}

#[test]
fn the_tester_reads_a_batch_and_a_scenario_given_in_parts_whole() {
    let (_, body) = parts();
    for part in ["`qa.read_batch`", "`next` is null", "in parts"] {
        assert!(body.contains(part), "{part:?} is missing");
    }
}
