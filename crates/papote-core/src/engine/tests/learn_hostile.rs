//! The teacher's lessons against a hostile or stale world: a source outside the selection, a
//! second lesson on text the first replaced, answers that do not fit the card, a file changed
//! before the person applies, and a folder that refuses the write.

use super::World;
use super::confirm_notify::result_of;
use super::learn::{Disk, learn, lesson, setup};
use crate::agent_file::{AgentFiles, AgentText};
use crate::card::{Card, CardAnswer, CardOutcome, CardStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::learn::lesson::{INSTRUCTIONS_FILE, LessonAnswer, LessonChoice, LessonResult};
use serde_json::{Value, json};
use std::sync::Arc;

const REVIEWER: &str = ".papote/agents/reviewer.md";

pub(super) fn apply(text: Option<&str>) -> LessonAnswer {
    LessonAnswer {
        choice: LessonChoice::Apply,
        text: text.map(str::to_owned),
        comment: None,
    }
}

fn skip(text: Option<&str>) -> LessonAnswer {
    LessonAnswer {
        choice: LessonChoice::Skip,
        text: text.map(str::to_owned),
        comment: None,
    }
}

fn replying(mut answer: LessonAnswer, comment: &str) -> LessonAnswer {
    answer.comment = Some(comment.to_owned());
    answer
}

fn comments(w: &World, card: &Card) -> Vec<Option<String>> {
    let card = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    let Some(CardOutcome::Lessons(o)) = &card.outcome else {
        panic!("{:?}", card.outcome)
    };
    o.lessons.iter().map(|l| l.comment.clone()).collect()
}

#[test]
fn a_reply_reaches_the_outcome_and_the_result_on_apply_and_on_skip() {
    let (mut w, _) = setup();
    let card = proposed(&mut w, |s, m| {
        vec![
            lesson(s, m, INSTRUCTIONS_FILE, "", "One."),
            lesson(s, m, INSTRUCTIONS_FILE, "", "Two."),
        ]
    });
    let answers = vec![
        replying(apply(None), "  apply but word it differently next time  "),
        replying(skip(None), "this is wrong because of X"),
    ];
    answer(&w, &card, answers).unwrap();
    assert_eq!(
        comments(&w, &card),
        [
            Some("apply but word it differently next time".to_owned()),
            Some("this is wrong because of X".to_owned())
        ]
    );
    let (text, _) = result_of(&w, "toolu_1");
    assert!(
        text.contains("applied. The person replied: apply but word it differently next time"),
        "{text}"
    );
    assert!(
        text.contains("skipped by the person. The person replied: this is wrong because of X"),
        "{text}"
    );
}

#[test]
fn a_blank_reply_is_dropped() {
    let (mut w, _) = setup();
    let card = proposed(&mut w, |s, m| {
        vec![lesson(s, m, INSTRUCTIONS_FILE, "", "Rule.")]
    });
    answer(&w, &card, vec![replying(apply(None), " \n\t ")]).unwrap();
    assert_eq!(comments(&w, &card), [None]);
    let (text, _) = result_of(&w, "toolu_1");
    assert!(!text.contains("The person replied"), "{text}");
}

#[test]
fn an_over_long_reply_is_refused() {
    let (mut w, disk) = setup();
    let card = proposed(&mut w, |s, m| {
        vec![lesson(s, m, INSTRUCTIONS_FILE, "", "Rule.")]
    });
    let long = "x".repeat(2_001);
    for bad in [replying(apply(None), &long), replying(skip(None), &long)] {
        let err = answer(&w, &card, vec![bad]).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{err:?}");
    }
    assert_eq!(w.pending_card().id, card.id, "still waiting");
    assert!(disk.0.lock().unwrap().get(INSTRUCTIONS_FILE).is_none());
    answer(&w, &card, vec![replying(skip(None), &"x".repeat(2_000))]).unwrap();
}

/// Has the teacher propose `lessons` (given the source conversation and its first message)
/// and returns the `lessons` card.
pub(super) fn proposed(
    w: &mut World,
    lessons: impl Fn(&ConversationId, &str) -> Vec<Value>,
) -> Card {
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__propose_lesson",
        json!({ "lessons": lessons(&source, &message) }),
    );
    w.provider.push_text("Done.");
    learn(w);
    w.pending_card()
}

pub(super) fn answer(
    w: &World,
    card: &Card,
    lessons: Vec<LessonAnswer>,
) -> Result<(), EngineError> {
    let resumed = block_on(
        w.engine
            .answer_card(&card.id, &CardAnswer::Lessons { lessons }),
    )?;
    if let Some(run) = resumed {
        block_on(w.engine.drive(&run))?;
    }
    Ok(())
}

pub(super) type Outcomes = (Option<CardStatus>, Vec<(LessonResult, Option<String>)>);

pub(super) fn outcomes(w: &World, card: &Card) -> Outcomes {
    let card = w.cards().into_iter().find(|c| c.id == card.id).unwrap();
    let Some(CardOutcome::Lessons(o)) = &card.outcome else {
        panic!("{:?}", card.outcome)
    };
    let results = o
        .lessons
        .iter()
        .map(|l| (l.result, l.reason.clone()))
        .collect();
    (card.status, results)
}

#[test]
fn a_source_outside_the_selection_is_refused() {
    let (mut w, disk) = setup();
    let message = w.messages()[0].id.to_string();
    let other = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    w.provider.push_tool_call(
        "toolu_1",
        "papote__propose_lesson",
        json!({ "lessons": [lesson(&other, &message, INSTRUCTIONS_FILE, "", "Rule.")] }),
    );
    w.provider.push_text("Nothing.");
    learn(&mut w);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(text.starts_with("lesson 1: the source must be"), "{text}");
    assert_eq!(disk.0.lock().unwrap().len(), 1, "nothing written");
}

#[test]
fn a_second_lesson_on_text_the_first_replaced_is_refused_by_its_number() {
    let (mut w, _) = setup();
    let source = w.conv.clone();
    let message = w.messages()[0].id.to_string();
    let old = "Review the code the person points at.";
    w.provider.push_tool_call(
        "toolu_1",
        "papote__propose_lesson",
        json!({ "lessons": [
            lesson(&source, &message, REVIEWER, old, "Review the diff."),
            lesson(&source, &message, REVIEWER, old, "Review the tests."),
        ] }),
    );
    w.provider.push_text("Nothing.");
    learn(&mut w);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.starts_with("lesson 2: "), "{text}");
    assert!(text.contains("not in the file"), "{text}");
}

#[test]
fn answers_that_do_not_fit_the_card_change_nothing() {
    let (mut w, disk) = setup();
    let card = proposed(&mut w, |s, m| {
        vec![lesson(s, m, INSTRUCTIONS_FILE, "", "Rule.")]
    });
    let too_long = "x".repeat(8_001);
    for bad in [
        vec![],
        vec![apply(None), apply(None)],
        vec![apply(Some(&too_long))],
        // Checked even on a lesson the person skips.
        vec![skip(Some(&too_long))],
    ] {
        let err = answer(&w, &card, bad).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{err:?}");
    }
    assert_eq!(w.pending_card().id, card.id, "still waiting");
    assert!(disk.0.lock().unwrap().get(INSTRUCTIONS_FILE).is_none());
}

#[test]
fn a_file_changed_before_apply_fails_its_lesson_and_not_the_others() {
    let (mut w, disk) = setup();
    let card = proposed(&mut w, |s, m| {
        vec![
            lesson(
                s,
                m,
                REVIEWER,
                "Review the code the person points at.",
                "Review the diff.",
            ),
            lesson(s, m, INSTRUCTIONS_FILE, "", "Rule."),
        ]
    });
    // The person rewrote the reviewer before applying.
    let rewritten = disk.0.lock().unwrap()[REVIEWER]
        .replace("Review the code the person points at.", "Something else.");
    disk.0.lock().unwrap().insert(REVIEWER.into(), rewritten);
    answer(&w, &card, vec![apply(None), apply(None)]).unwrap();
    let (status, results) = outcomes(&w, &card);
    assert_eq!(status, Some(CardStatus::Answered));
    assert_eq!(results[0].0, LessonResult::Failed);
    let reason = results[0].1.as_deref().unwrap_or_default();
    assert!(reason.contains("not in the file"), "{results:?}");
    assert_eq!(results[1].0, LessonResult::Applied);
    assert_eq!(disk.0.lock().unwrap()[INSTRUCTIONS_FILE], "Rule.\n");
    assert!(disk.0.lock().unwrap()[REVIEWER].contains("Something else."));
}

#[test]
fn skipping_every_lesson_declines_the_card_and_drops_typed_text() {
    let (mut w, disk) = setup();
    let card = proposed(&mut w, |s, m| {
        vec![lesson(s, m, INSTRUCTIONS_FILE, "", "Rule.")]
    });
    answer(&w, &card, vec![skip(Some("Other rule."))]).unwrap();
    let (status, results) = outcomes(&w, &card);
    assert_eq!(status, Some(CardStatus::Declined));
    assert_eq!(results, [(LessonResult::Skipped, None)]);
    assert!(disk.0.lock().unwrap().get(INSTRUCTIONS_FILE).is_none());
}

/// A folder that reads like [`Disk`] and refuses every write.
struct ReadOnly(Arc<Disk>);

#[async_trait::async_trait]
impl AgentFiles for ReadOnly {
    async fn workspace_files(&self, folder: &str) -> Vec<AgentText> {
        self.0.workspace_files(folder).await
    }
    async fn read_text(&self, folder: &str, path: &str) -> Result<Option<String>, String> {
        self.0.read_text(folder, path).await
    }
    async fn write_text(&self, _folder: &str, _path: &str, _text: &str) -> Result<(), String> {
        Err("read-only".into())
    }
}

#[test]
fn a_write_the_folder_refuses_fails_every_applied_lesson_on_that_file() {
    let (mut w, disk) = setup();
    let card = proposed(&mut w, |s, m| {
        vec![
            lesson(s, m, INSTRUCTIONS_FILE, "", "One."),
            lesson(s, m, INSTRUCTIONS_FILE, "", "Two."),
            lesson(s, m, INSTRUCTIONS_FILE, "", "Three."),
        ]
    });
    w.engine = w
        .restarted()
        .with_agent_files(Arc::new(ReadOnly(disk.clone())));
    answer(&w, &card, vec![apply(None), skip(None), apply(None)]).unwrap();
    let (status, results) = outcomes(&w, &card);
    assert_eq!(status, Some(CardStatus::Answered));
    let kinds: Vec<LessonResult> = results.iter().map(|r| r.0).collect();
    assert_eq!(
        kinds,
        [
            LessonResult::Failed,
            LessonResult::Skipped,
            LessonResult::Failed
        ]
    );
    let reason = results[0].1.as_deref().unwrap_or_default();
    assert!(
        reason.contains("could not be written: read-only"),
        "{reason}"
    );
    assert!(disk.0.lock().unwrap().get(INSTRUCTIONS_FILE).is_none());
}
