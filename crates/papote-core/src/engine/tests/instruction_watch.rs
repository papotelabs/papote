//! An instruction or agent file changed outside a lesson raises a notice in the bell at the next
//! step that reads the workspace's files, whichever agent runs it; a lesson the person applied
//! raises none.

use super::agents::REVIEWER;
use super::learn::{learn, lesson, setup};
use crate::card::CardAnswer;
use crate::fakes::block_on;
use crate::learn::lesson::{LessonAnswer, LessonChoice};
use serde_json::json;

const TITLE: &str = "Instructions changed outside Papote";

fn notices(w: &super::World) -> String {
    format!("{:?}", w.sink.notifications())
}

#[test]
fn an_agent_file_changed_outside_a_lesson_raises_a_notice_naming_its_new_tools() {
    // The world's conversation runs the Assistant: the reviewer's file is not its agent.
    let (w, disk) = setup();
    assert!(!notices(&w).contains(TITLE), "the first read is a baseline");
    let widened = REVIEWER.replace(
        "tools: [files.read, papote.guide]",
        "tools: [files.read, papote.guide, git.push]",
    );
    disk.0
        .lock()
        .unwrap()
        .insert(".papote/agents/reviewer.md".into(), widened);
    w.provider.push_text("ok");
    w.send("Again.");
    let told = notices(&w);
    assert!(told.contains(TITLE), "{told}");
    assert!(
        told.contains(".papote/agents/reviewer.md") && told.contains("git.push"),
        "{told}"
    );
}

#[test]
fn a_lesson_the_person_applied_raises_no_notice() {
    let (mut w, disk) = setup();
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__propose_lesson",
        json!({ "lessons": [
            lesson(&source, &message, ".papote/agents/reviewer.md",
                   "Review the code the person points at.", "Review the diff the person points at."),
        ] }),
    );
    w.provider.push_text("Applied.");
    learn(&mut w);
    let card = w.pending_card();
    let answers = vec![LessonAnswer {
        choice: LessonChoice::Apply,
        text: None,
        comment: None,
    }];
    let resumed = block_on(
        w.engine
            .answer_card(&card.id, &CardAnswer::Lessons { lessons: answers }),
    )
    .unwrap()
    .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();
    assert!(
        disk.0.lock().unwrap()[".papote/agents/reviewer.md"]
            .contains("Review the diff the person points at.")
    );

    // A new conversation reads the files again: the lesson's change is no news.
    w.conv = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    w.provider.push_text("ok");
    w.send("Hello");
    assert!(!notices(&w).contains(TITLE), "{}", notices(&w));
}
