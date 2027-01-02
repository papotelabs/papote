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
    let agents = LessonTargets {
        workspace_agents: vec![".papote/agents/reviewer.md".to_owned()],
        ..Default::default()
    };
    assert!(check_target(INSTRUCTIONS_FILE, &agents).is_ok());
    assert!(check_target(".papote/agents/reviewer.md", &agents).is_ok());
    assert!(check_target(".papote/agents/other.md", &agents).is_err());
    assert!(
        check_target("agents/engineer.md", &agents).is_err(),
        "a plugin's file"
    );
    assert!(check_target(".papote/agents/overrides/papote.teacher.md", &agents).is_ok());
    assert!(check_target(".papote/agents/overrides/assistant.md", &agents).is_err());
    assert!(check_target(".papote/agents/overrides/papote.agent-writer.md", &agents).is_err());
    assert!(check_target(".papote/agents/overrides/docker.engineer.md", &agents).is_err());
    assert!(check_target("AGENTS.md", &agents).is_err());
    assert!(check_target("../.papote/instructions.md", &agents).is_err());
}

#[test]
fn a_source_file_is_a_target_only_where_the_workspace_holds_it() {
    use crate::agents::{AGENT_WRITER_SOURCE, ASSISTANT_SOURCE, HOME_SOURCE};
    use crate::agents::{RULES_SOURCE, SOURCES, TEACHER_SOURCE};
    let engineer = "plugins/git/agents/engineer.md";
    // Any workspace: Papote's own files and a plugin's are refused, each with what to do.
    let none = LessonTargets::default();
    for path in SOURCES {
        let refused = check_target(path, &none).unwrap_err();
        assert!(refused.contains("not Papote's source"), "{path}: {refused}");
        assert!(refused.contains(INSTRUCTIONS_FILE), "{path}: {refused}");
    }
    let refused = check_target(engineer, &none).unwrap_err();
    assert!(refused.contains("may only edit"), "{refused}");
    assert!(refused.contains("under a heading naming it"), "{refused}");

    // Papote's source, where the plugin `git` is read from `plugins/git`.
    let source = LessonTargets {
        workspace_agents: Vec::new(),
        own: SOURCES.to_vec(),
        plugin_agents: [("git.engineer".to_owned(), engineer.to_owned())].into(),
    };
    let held = [
        RULES_SOURCE,
        ASSISTANT_SOURCE,
        HOME_SOURCE,
        AGENT_WRITER_SOURCE,
        crate::agents::SETTINGS_SOURCE,
        TEACHER_SOURCE,
        engineer,
    ];
    for path in held {
        assert!(check_target(path, &source).is_ok(), "{path}");
    }
    // Nothing beside them: another file of the plugin, of the crate, an installed plugin's.
    for path in [
        "plugins/git/plugin.json",
        "plugins/git/agents/other.md",
        "plugins/docker/agents/engineer.md",
        "crates/papote-core/src/agents/mod.rs",
        "crates/papote-core/src/agents/../rules.md",
        "agents/engineer.md",
    ] {
        assert!(check_target(path, &source).is_err(), "{path}");
    }
    // An override stays out even there, but the Teacher's.
    assert!(check_target(".papote/agents/overrides/assistant.md", &source).is_err());
    assert!(check_target(".papote/agents/overrides/papote.agent-writer.md", &source).is_err());
    assert!(check_target(".papote/agents/overrides/git.engineer.md", &source).is_err());
}

#[test]
fn a_source_agent_file_keeps_its_front_matter_and_the_rules_are_plain_text() {
    use crate::agents::{ASSISTANT_FILE, ASSISTANT_SOURCE, RULES, RULES_SOURCE, TEACHER_FILE};
    use crate::agents::{HOME_FILE, HOME_SOURCE, TEACHER_SOURCE};
    // The rules have no front matter to keep: any text within the cap.
    assert!(check_result(RULES_SOURCE, RULES, "Be kind.\n", 8192).is_ok());
    assert!(check_result(RULES_SOURCE, RULES, &"a".repeat(9000), 8192).is_err());
    // A shipped agent file: its body, never its front matter.
    let body = ASSISTANT_FILE.replace("You are the Assistant", "You are the helpful Assistant");
    assert!(check_result(ASSISTANT_SOURCE, ASSISTANT_FILE, &body, 8192).is_ok());
    let renamed = ASSISTANT_FILE.replace("name: assistant", "name: helper");
    let refused = check_result(ASSISTANT_SOURCE, ASSISTANT_FILE, &renamed, 8192);
    assert!(refused.unwrap_err().contains("front matter"));
    let wider = TEACHER_FILE.replace("  - files.search", "  - files.search\n  - files.write");
    assert_ne!(wider, TEACHER_FILE);
    let refused = check_result(TEACHER_SOURCE, TEACHER_FILE, &wider, 65_536);
    assert!(refused.unwrap_err().contains("front matter"));
    // The Home file: its body, never the list of the core's tools it names.
    let body = HOME_FILE.replace("## Papote itself", "## About Papote itself");
    assert_ne!(body, HOME_FILE);
    assert!(check_result(HOME_SOURCE, HOME_FILE, &body, 8192).is_ok());
    let wider = HOME_FILE.replace("  - papote.close", "  - papote.close\n  - files.write");
    assert_ne!(wider, HOME_FILE);
    let refused = check_result(HOME_SOURCE, HOME_FILE, &wider, 8192);
    assert!(refused.unwrap_err().contains("front matter"));
    // A plugin's agent file, the same.
    let target = "plugins/git/agents/engineer.md";
    let wider = REVIEWER.replace("tools: files.read", "tools: files.*");
    let refused = check_result(target, REVIEWER, &wider, 8192);
    assert!(refused.unwrap_err().contains("front matter"));
    let headless = check_result(target, REVIEWER, "Read the diff first.\n", 8192);
    assert!(headless.is_err(), "it must still load");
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

/// A lesson on an instructions file with a conditional block: one added at the end is never
/// caught inside an open block, an edit inside a block keeps it, and one that would break a
/// block is refused.
#[test]
fn a_lesson_never_breaks_a_block_of_the_instructions_file() {
    let closed = "A.\n\n<!-- when tool:git.stage -->\nPull first.\n<!-- end -->\n";
    let added = apply_edit(closed, "", "B.").unwrap();
    assert_eq!(added, format!("{}\n\nB.\n", closed.trim_end()));
    let git = crate::conditions::Setup::offering(["git.stage"]);
    let none = crate::conditions::Setup::default();
    assert_eq!(
        crate::conditions::render_workspace(&added, &none),
        "A.\n\nB.\n"
    );
    assert!(check_result(INSTRUCTIONS_FILE, closed, &added, 8192).is_ok());
    // A block left open at the end is closed before the lesson, which every agent then reads.
    let open = "A.\n<!-- when git -->\nPull first.\n";
    let added = apply_edit(open, "", "B.").unwrap();
    assert_eq!(
        added,
        "A.\n<!-- when git -->\nPull first.\n<!-- end -->\n\nB.\n"
    );
    assert!(crate::conditions::render_workspace(&added, &none).ends_with("B.\n"));
    assert!(check_result(INSTRUCTIONS_FILE, open, &added, 8192).is_ok());
    // An edit inside the block stays in it.
    let inside = apply_edit(closed, "Pull first.", "Pull, then push.").unwrap();
    assert!(check_result(INSTRUCTIONS_FILE, closed, &inside, 8192).is_ok());
    assert!(crate::conditions::render_workspace(&inside, &git).contains("Pull, then push."));
    assert!(!crate::conditions::render_workspace(&inside, &none).contains("Pull"));
    // Removing an `end`, or nesting a block, is refused; removing the whole block is not.
    for (old, new) in [
        ("Pull first.\n<!-- end -->", "Pull first."),
        ("Pull first.", "<!-- when git -->\nPull first."),
    ] {
        let broken = apply_edit(closed, old, new).unwrap();
        let why = check_result(INSTRUCTIONS_FILE, closed, &broken, 8192).unwrap_err();
        assert!(why.contains("breaks a `<!-- when … -->` block"), "{why}");
    }
    let whole = "<!-- when tool:git.stage -->\nPull first.\n<!-- end -->\n";
    let gone = apply_edit(closed, whole, "").unwrap();
    assert!(check_result(INSTRUCTIONS_FILE, closed, &gone, 8192).is_ok());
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
    assert!(!text.contains(ANSWER_THE_DISCUSSED));
    assert!(fallback(&data).contains("+ a"));
}

#[test]
fn the_choices_and_results_keep_their_wire_names() {
    assert_eq!(json!(LessonChoice::Discuss), json!("discuss"));
    assert_eq!(json!(LessonResult::Discussed), json!("discussed"));
    let answer: LessonAnswer =
        serde_json::from_value(json!({ "choice": "discuss", "comment": "why?" })).unwrap();
    assert_eq!(answer.choice, LessonChoice::Discuss);
}

#[test]
fn the_result_text_of_a_discussed_lesson_gives_the_reply_the_draft_and_the_next_step() {
    let lessons = parse_lessons(&json!({ "lessons": [
        lesson(INSTRUCTIONS_FILE, "", "a"),
        lesson(INSTRUCTIONS_FILE, "", "b"),
    ] }))
    .unwrap();
    let data = LessonsData {
        title: "Lessons".into(),
        lessons,
    };
    let discussed = |text: Option<&str>, comment: &str| LessonOutcome {
        result: LessonResult::Discussed,
        text: text.map(str::to_owned),
        reason: None,
        comment: Some(comment.into()),
    };
    let outcome = LessonsOutcome {
        lessons: vec![
            discussed(None, "too broad"),
            discussed(Some("my wording"), "more like this"),
        ],
    };
    let text = result_text(&data, &outcome);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "Lesson 1 (.papote/instructions.md): not written: the person wants to discuss it. \
             The person replied: too broad",
            "Lesson 2 (.papote/instructions.md): not written: the person wants to discuss it. \
             The person replied: more like this",
            "The person's draft of lesson 2, not written either: my wording",
            ANSWER_THE_DISCUSSED,
        ]
    );
    assert!(ANSWER_THE_DISCUSSED.contains("answer their reply"));
    assert!(ANSWER_THE_DISCUSSED.contains("new papote__propose_lesson call"));
    assert!(!text.contains(APPLIES_FROM_NEXT_STEP));
}
