use super::*;
use serde_json::json;

const REVIEWER: &str =
    "---\nname: reviewer\ndescription: Reviews.\ntools: files.read\n---\nRead the diff first.\n";

fn lesson(target: &str, old: &str, new: &str) -> Value {
    json!({
        "finding": "It guessed the test command",
        "target": target,
        "source": { "conversation": "c_01JD3X9A2K0000000000000000", "message": "m_01JD3X9A2K0000000000000000" },
        "old": old, "new": new
    })
}

#[test]
fn parses_and_bounds_the_lessons() {
    let ok =
        parse_lessons(&json!({ "lessons": [lesson(INSTRUCTIONS_FILE, "", "Run tests with x.")] }));
    assert_eq!(ok.unwrap().len(), 1);
    assert!(parse_lessons(&json!({ "lessons": [] })).is_err());
    let many: Vec<Value> = (0..=MAX_LESSONS)
        .map(|_| lesson(INSTRUCTIONS_FILE, "", "a"))
        .collect();
    assert!(parse_lessons(&json!({ "lessons": many })).is_err());
    let same = parse_lessons(&json!({ "lessons": [lesson(INSTRUCTIONS_FILE, "a", "a")] }));
    assert!(same.unwrap_err().contains("same"));
    let mut two_lines = lesson(INSTRUCTIONS_FILE, "", "a");
    two_lines["finding"] = json!("one\ntwo");
    assert!(parse_lessons(&json!({ "lessons": [two_lines] })).is_err());
    let mut no_source = lesson(INSTRUCTIONS_FILE, "", "a");
    no_source.as_object_mut().unwrap().remove("source");
    assert!(
        parse_lessons(&json!({ "lessons": [no_source] })).is_err(),
        "a source is required"
    );
}

#[test]
fn only_the_instructions_and_the_workspace_agents_are_targets() {
    let agents = vec![".papote/agents/reviewer.md".to_owned()];
    assert!(check_target(INSTRUCTIONS_FILE, &agents).is_ok());
    assert!(check_target(".papote/agents/reviewer.md", &agents).is_ok());
    assert!(check_target(".papote/agents/other.md", &agents).is_err());
    assert!(
        check_target("agents/engineer.md", &agents).is_err(),
        "a plugin's file"
    );
    assert!(check_target(".papote/agents/overrides/papote.teacher.md", &agents).is_ok());
    assert!(check_target(".papote/agents/overrides/assistant.md", &agents).is_err());
    assert!(check_target(".papote/agents/overrides/docker.engineer.md", &agents).is_err());
    assert!(check_target("AGENTS.md", &agents).is_err());
    assert!(check_target("../.papote/instructions.md", &agents).is_err());
}

#[test]
fn edits_replace_once_or_append() {
    assert_eq!(apply_edit("", "", "Rule.").unwrap(), "Rule.\n");
    assert_eq!(apply_edit("A.\n", "", "B.\n").unwrap(), "A.\n\nB.\n");
    assert_eq!(apply_edit("A. B.", "B.", "C.").unwrap(), "A. C.");
    assert!(apply_edit("A.", "Z", "C").is_err());
    assert!(
        apply_edit("A. A.", "A.", "C")
            .unwrap_err()
            .contains("2 times")
    );
    // Overlapping occurrences make the target ambiguous too.
    assert!(
        apply_edit("- a\n- a\n- a", "- a\n- a", "- b")
            .unwrap_err()
            .contains("2 times")
    );
    assert!(apply_edit("é é", "é", "e").unwrap_err().contains("2 times"));
}

#[test]
fn results_keep_the_cap_and_the_front_matter() {
    assert!(check_result(INSTRUCTIONS_FILE, "", "short", 10).is_ok());
    assert!(check_result(INSTRUCTIONS_FILE, "", "much too long", 10).is_err());
    // A file already over the cap may shrink.
    assert!(check_result(INSTRUCTIONS_FILE, "much too long!", "much too long", 10).is_ok());
    let target = ".papote/agents/reviewer.md";
    let body = REVIEWER.replace("Read the diff first.", "Read the whole diff first.");
    assert!(check_result(target, REVIEWER, &body, 8192).is_ok());
    let wider = REVIEWER.replace("tools: files.read", "tools: files.*");
    assert!(
        check_result(target, REVIEWER, &wider, 8192)
            .unwrap_err()
            .contains("front matter")
    );
}

#[test]
fn the_result_text_says_each_choice() {
    let lessons = parse_lessons(&json!({ "lessons": [
        lesson(INSTRUCTIONS_FILE, "", "a"),
        lesson(INSTRUCTIONS_FILE, "", "b"),
        lesson(INSTRUCTIONS_FILE, "x", "c"),
    ] }))
    .unwrap();
    let data = LessonsData {
        title: "Lessons".into(),
        lessons,
    };
    let outcome = LessonsOutcome {
        lessons: vec![
            LessonOutcome {
                result: LessonResult::Applied,
                text: Some("edited".into()),
                reason: None,
                comment: None,
            },
            LessonOutcome {
                result: LessonResult::Skipped,
                text: None,
                reason: None,
                comment: Some("wrong".into()),
            },
            LessonOutcome {
                result: LessonResult::Failed,
                text: None,
                reason: Some("gone".into()),
                comment: None,
            },
        ],
    };
    let text = result_text(&data, &outcome);
    assert!(text.contains("Lesson 2: skipped by the person. The person replied: wrong"));
    assert!(
        text.contains(
            "Lesson 1 (.papote/instructions.md): applied, with the person's edit: edited"
        )
    );
    assert!(text.contains("Lesson 2: skipped"));
    assert!(text.contains("Lesson 3: not written: gone"));
    assert!(text.ends_with(APPLIES_FROM_NEXT_STEP));
    assert!(fallback(&data).contains("+ a"));
}
