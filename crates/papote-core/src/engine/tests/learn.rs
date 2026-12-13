//! Learning from conversations: `Engine::learn` starts the teacher on selected conversations;
//! it reads only those, proposes lessons on a `lessons` card, and the core writes them only on
//! **Apply**, to `.papote/instructions.md` or a workspace agent's body, which every agent then
//! reads.

use super::World;
use super::agents::{REVIEWER, with_agents};
use super::confirm_notify::result_of;
use crate::agent_file::{AgentFiles, AgentText};
use crate::card::{CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::learn::lesson::{INSTRUCTIONS_FILE, LessonAnswer, LessonChoice, LessonResult};
use crate::learn::{LEARNING_TAG, TEACHER};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// A workspace folder in memory: the agent files and the instructions file.
#[derive(Default)]
pub(super) struct Disk(pub(super) Mutex<BTreeMap<String, String>>);

#[async_trait::async_trait]
impl AgentFiles for Disk {
    async fn workspace_files(&self, _folder: &str) -> Vec<AgentText> {
        let files = self.0.lock().unwrap();
        files
            .iter()
            .filter(|(p, _)| {
                p.starts_with(".papote/agents/") && !p.starts_with(".papote/agents/overrides/")
            })
            .map(|(p, t)| AgentText {
                path: p.clone(),
                text: Ok(t.clone()),
            })
            .collect()
    }
    async fn override_files(&self, _folder: &str) -> Vec<AgentText> {
        let files = self.0.lock().unwrap();
        files
            .iter()
            .filter(|(p, _)| p.starts_with(".papote/agents/overrides/"))
            .map(|(p, t)| AgentText {
                path: p.clone(),
                text: Ok(t.clone()),
            })
            .collect()
    }
    async fn read_text(&self, _folder: &str, path: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(path).cloned())
    }
    async fn write_text(&self, _folder: &str, path: &str, text: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(path.into(), text.into());
        Ok(())
    }
}

/// A world with a folder, the agent `reviewer`, the plugin agent `git.engineer`, and one
/// finished conversation to learn from (the world's).
pub(super) fn setup() -> (World, Arc<Disk>) {
    let (mut w, _) = with_agents();
    let disk = Arc::new(Disk::default());
    disk.0
        .lock()
        .unwrap()
        .insert(".papote/agents/reviewer.md".into(), REVIEWER.into());
    w.engine = w.restarted().with_agent_files(disk.clone());
    w.provider.push_text("I guessed: cargo test --all.");
    w.send("Run the tests");
    (w, disk)
}

pub(super) fn lesson(
    source: &ConversationId,
    message: &str,
    target: &str,
    old: &str,
    new: &str,
) -> Value {
    json!({ "finding": "It guessed the test command", "target": target,
            "source": { "conversation": source.to_string(), "message": message },
            "old": old, "new": new })
}

/// Starts the teacher on the world's conversation and drives it; the world's conversation is
/// then the teacher's.
pub(super) fn learn(w: &mut World) -> ConversationId {
    let source = w.conv.clone();
    let (conv, turn) = block_on(w.engine.learn(
        &w.slug,
        std::slice::from_ref(&source),
        &Default::default(),
    ))
    .unwrap();
    w.conv = conv.id.clone();
    block_on(w.engine.drive(&turn)).unwrap();
    source
}

#[test]
fn the_teacher_reads_proposes_and_writes_only_what_the_person_applies() {
    let (mut w, disk) = setup();
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__read_conversation",
        json!({ "conversation": source.to_string() }),
    );
    w.provider.push_tool_call(
        "toolu_2",
        "papote__propose_lesson",
        json!({ "lessons": [
            lesson(&source, &message, INSTRUCTIONS_FILE, "", "Run tests with `cargo test -p core`."),
            lesson(&source, &message, ".papote/agents/reviewer.md",
                   "Review the code the person points at.", "Review the diff the person points at."),
            lesson(&source, &message, INSTRUCTIONS_FILE, "", "A weak lesson."),
        ] }),
    );
    w.provider.push_text("Two lessons applied.");
    learn(&mut w);

    let conv = w.conversation();
    assert_eq!(conv.agent, TEACHER);
    assert_eq!(conv.tags, vec![LEARNING_TAG.to_owned()]);
    assert_eq!(conv.learning_from, vec![source.clone()]);
    assert_eq!(conv.title, "Lessons from \"Run the tests\"");
    let request = w.provider.requests().last().cloned().unwrap();
    assert!(request.system.contains("You are the Teacher of Papote"));
    let offered: Vec<&str> = request.tools.iter().map(|t| t.name.as_str()).collect();
    assert!(offered.contains(&"papote__propose_lesson"), "{offered:?}");
    assert!(!offered.contains(&"papote__run_trimmed"), "{offered:?}");
    let (read, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error && read.contains("Run the tests"), "{read}");

    // Nothing is written before the person answers.
    let card = w.pending_card();
    assert_eq!(card.kind(), "lessons");
    assert!(disk.0.lock().unwrap().get(INSTRUCTIONS_FILE).is_none());
    let answers = vec![
        LessonAnswer {
            choice: LessonChoice::Apply,
            text: Some("Run tests with `cargo test`.".into()),
            comment: None,
        },
        LessonAnswer {
            choice: LessonChoice::Apply,
            text: None,
            comment: None,
        },
        LessonAnswer {
            choice: LessonChoice::Skip,
            text: None,
            comment: None,
        },
    ];
    let resumed = block_on(
        w.engine
            .answer_card(&card.id, &CardAnswer::Lessons { lessons: answers }),
    )
    .unwrap()
    .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();

    let files = disk.0.lock().unwrap().clone();
    assert_eq!(files[INSTRUCTIONS_FILE], "Run tests with `cargo test`.\n");
    assert!(files[".papote/agents/reviewer.md"].contains("Review the diff the person points at."));
    assert!(files[".papote/agents/reviewer.md"].starts_with("---\nname: reviewer"));
    let card = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    assert_eq!(card.status, Some(CardStatus::Answered));
    let Some(CardOutcome::Lessons(o)) = &card.outcome else {
        panic!("{:?}", card.outcome)
    };
    let results: Vec<LessonResult> = o.lessons.iter().map(|l| l.result).collect();
    assert_eq!(
        results,
        [
            LessonResult::Applied,
            LessonResult::Applied,
            LessonResult::Skipped
        ]
    );
    let (result, _) = result_of(&w, "toolu_2");
    assert!(result.contains("with the person's edit"), "{result}");
    assert!(result.contains("Lesson 3: skipped"), "{result}");
    assert_eq!(w.turn(&resumed).status, TurnStatus::Completed);

    // Every agent of the workspace now reads the lesson.
    let mut w = w;
    w.conv = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    w.provider.push_text("ok");
    w.send("Hello");
    let system = w.provider.requests().last().unwrap().system.clone();
    assert!(
        system.contains("## Workspace instructions\nRun tests with `cargo test`."),
        "{system}"
    );
}

#[test]
fn the_core_holds_the_teacher_to_its_selection_and_its_targets() {
    let (mut w, disk) = setup();
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    // Another conversation, not selected.
    let other = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    let calls = [
        (
            "toolu_1",
            "papote__read_conversation",
            json!({ "conversation": other.to_string() }),
        ),
        (
            "toolu_2",
            "papote__propose_lesson",
            json!({ "lessons": [
            lesson(&source, &message, "agents/engineer.md", "", "Commit less.") ] }),
        ),
        (
            "toolu_3",
            "papote__propose_lesson",
            json!({ "lessons": [
            lesson(&source, &message, ".papote/agents/reviewer.md",
                   "tools: [files.read, papote.guide]", "tools: [files.*]") ] }),
        ),
        (
            "toolu_4",
            "papote__propose_lesson",
            json!({ "lessons": [
            lesson(&source, "m_01JD3X9A2K0000000000000099", INSTRUCTIONS_FILE, "", "Rule.") ] }),
        ),
        (
            "toolu_5",
            "papote__call_agent",
            json!({ "agent": "reviewer", "task": "x", "mode": "nested" }),
        ),
        (
            "toolu_6",
            "papote__run_trimmed",
            json!({ "argv": ["cargo", "test"] }),
        ),
    ];
    for (id, name, input) in calls.clone() {
        w.provider.push_tool_call(id, name, input);
    }
    w.provider.push_text("Nothing to learn.");
    learn(&mut w);

    let expect = [
        ("toolu_1", "conversation not selected for this run"),
        ("toolu_2", "may only edit"),
        ("toolu_3", "front matter"),
        ("toolu_4", "is not in conversation"),
        ("toolu_5", "mode \"new\""),
        ("toolu_6", "unknown tool"),
    ];
    for (id, says) in expect {
        let (text, is_error) = result_of(&w, id);
        assert!(is_error && text.contains(says), "{id}: {text}");
    }
    assert!(
        w.cards()
            .iter()
            .all(|c| !matches!(c.body, CardBody::Lessons(_)))
    );
    assert_eq!(disk.0.lock().unwrap().len(), 1, "nothing written");
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn other_agents_get_no_teacher_tool_and_a_busy_conversation_cannot_be_learned_from() {
    let (w, _) = setup();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__read_conversation",
        json!({ "conversation": w.conv.to_string() }),
    );
    w.provider.push_text("done");
    w.send("Read yourself");
    let request = w.provider.requests()[1].clone();
    assert!(
        !request
            .tools
            .iter()
            .any(|t| t.name.contains("read_conversation"))
    );
    let (text, is_error) = result_of(&w, "toolu_1");
    // Named: an ordinary conversation may be given it (`papote.request_tool`).
    assert!(
        is_error && text.starts_with("papote.read_conversation exists but is not available"),
        "{text}"
    );

    // A conversation waiting on a card is refused, and so is an empty selection.
    w.provider
        .push_tool_call("toolu_2", "papote__ask", super::ask_input());
    w.send("Ask me");
    let busy = block_on(w.engine.learn(
        &w.slug,
        std::slice::from_ref(&w.conv),
        &Default::default(),
    ));
    assert!(matches!(busy, Err(EngineError::Conflict(_))), "{busy:?}");
    let none = block_on(w.engine.learn(&w.slug, &[], &Default::default()));
    assert!(matches!(none, Err(EngineError::Invalid(_))), "{none:?}");
}

const TEACHER_OVERRIDE: &str = ".papote/agents/overrides/papote.teacher.md";

/// The system prompt and the tool names of the teacher's first request, with `file` as its
/// override (none: the built-in text).
fn teacher_request(file: Option<&str>) -> (String, Vec<String>) {
    let (mut w, disk) = setup();
    if let Some(file) = file {
        disk.0
            .lock()
            .unwrap()
            .insert(TEACHER_OVERRIDE.into(), file.into());
    }
    w.provider.push_text("Nothing to learn.");
    learn(&mut w);
    let request = w.provider.requests().last().cloned().unwrap();
    let tools = request.tools.iter().map(|t| t.name.clone()).collect();
    (request.system, tools)
}

#[test]
fn a_loaded_override_replaces_the_built_in_text_but_not_the_tools() {
    let (built_in, built_in_tools) = teacher_request(None);
    assert!(built_in.contains("You are the Teacher of Papote"));

    let widened = "---\nname: teacher\ndescription: \"x\"\ntools: [files.write, papote.run_trimmed]\n---\n\nYou are a custom teacher.\n";
    let (system, tools) = teacher_request(Some(widened));
    assert!(system.contains("You are a custom teacher."), "{system}");
    assert!(!system.contains("You are the Teacher of Papote"));
    assert_eq!(tools, built_in_tools);
    assert!(!tools.iter().any(|t| t == "files__write"), "{tools:?}");
}

#[test]
fn a_broken_override_falls_back_to_the_built_in_text() {
    let (system, _) = teacher_request(Some("no front matter at all"));
    assert!(system.contains("You are the Teacher of Papote"), "{system}");
}

#[test]
fn a_lesson_may_edit_the_teachers_override_and_seeds_it_when_missing() {
    let (mut w, disk) = setup();
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__propose_lesson",
        json!({ "lessons": [
            lesson(&source, &message, TEACHER_OVERRIDE,
                   "Two good lessons beat ten weak ones.", "One good lesson beats ten weak ones."),
        ] }),
    );
    w.provider.push_text("Applied.");
    learn(&mut w);
    assert!(disk.0.lock().unwrap().get(TEACHER_OVERRIDE).is_none());
    let card = w.pending_card();
    let resumed = block_on(w.engine.answer_card(
        &card.id,
        &CardAnswer::Lessons {
            lessons: vec![LessonAnswer {
                choice: LessonChoice::Apply,
                text: None,
                comment: None,
            }],
        },
    ))
    .unwrap()
    .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();

    let file = disk
        .0
        .lock()
        .unwrap()
        .get(TEACHER_OVERRIDE)
        .cloned()
        .unwrap();
    assert!(file.starts_with("---\nname: teacher"), "{file}");
    assert!(file.contains("One good lesson beats ten weak ones."));
    assert!(file.contains("You are the Teacher of Papote"));
    assert!(!file.contains("Two good lessons beat"));
    // It was first written as the shipped file, whole: front matter and body, verbatim.
    assert_eq!(
        file,
        crate::agents::TEACHER_FILE.replace(
            "Two good lessons beat ten weak ones.",
            "One good lesson beats ten weak ones."
        )
    );
}

#[test]
fn a_lesson_cannot_edit_another_override() {
    let (mut w, disk) = setup();
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    for (i, target) in [
        ".papote/agents/overrides/assistant.md",
        ".papote/agents/overrides/git.engineer.md",
    ]
    .iter()
    .enumerate()
    {
        w.provider.push_tool_call(
            &format!("toolu_{}", i + 1),
            "papote__propose_lesson",
            json!({ "lessons": [lesson(&source, &message, target, "", "Rule.")] }),
        );
    }
    w.provider.push_text("Nothing.");
    learn(&mut w);
    for id in ["toolu_1", "toolu_2"] {
        let (text, is_error) = result_of(&w, id);
        assert!(is_error && text.contains("not one of"), "{id}: {text}");
    }
    assert_eq!(disk.0.lock().unwrap().len(), 1, "nothing written");
}

#[test]
fn read_instructions_shows_the_teacher_text_in_effect() {
    let (mut w, disk) = setup();
    disk.0.lock().unwrap().insert(
        TEACHER_OVERRIDE.into(),
        "---\nname: teacher\ndescription: \"x\"\n---\n\nCustom teacher words.\n".into(),
    );
    w.provider
        .push_tool_call("toolu_1", "papote__read_instructions", json!({}));
    w.provider.push_text("Read.");
    learn(&mut w);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(
        !is_error && text.contains("Custom teacher words."),
        "{text}"
    );
    assert!(text.contains(TEACHER_OVERRIDE), "{text}");
}

#[test]
fn read_instructions_shows_the_assistant_override_in_effect() {
    let (mut w, disk) = setup();
    disk.0.lock().unwrap().insert(
        ".papote/agents/overrides/assistant.md".into(),
        "---\nname: assistant\ndescription: Ours.\n---\nOur own Assistant words.\n".into(),
    );
    w.provider
        .push_tool_call("toolu_1", "papote__read_instructions", json!({}));
    w.provider.push_tool_call(
        "toolu_2",
        "papote__read_instructions",
        json!({ "agent": "assistant" }),
    );
    w.provider.push_text("Read.");
    learn(&mut w);
    for id in ["toolu_1", "toolu_2"] {
        let (text, is_error) = result_of(&w, id);
        assert!(!is_error, "{text}");
        assert!(text.contains("Our own Assistant words."), "{id}: {text}");
        assert!(
            text.contains("overrides/assistant.md is in effect"),
            "{text}"
        );
        assert!(text.contains("never a target"), "{text}");
    }
}

#[test]
fn the_estimate_names_the_model_and_counts_the_tokens() {
    let (w, _) = setup();
    let estimate = block_on(w.engine.learn_estimate(
        &w.slug,
        std::slice::from_ref(&w.conv),
        &Default::default(),
    ))
    .unwrap();
    assert!(estimate.tokens > 10, "{estimate:?}");
    assert!(!estimate.model.is_empty());
}
