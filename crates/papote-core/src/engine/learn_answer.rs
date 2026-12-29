//! The person's answer to the teacher's `lessons` card (wiki: Core tools and cards ›
//! `papote.propose_lesson`): each lesson applied to its file as it is now, checked again, and
//! each file written once; or skipped; or sent back to the teacher for discussion.

use super::learn_tools::LessonContext;
use super::{Engine, EngineError};
use crate::card::{CardOutcome, CardStatus};
use crate::conversation::Conversation;
use crate::learn::lesson::{
    Lesson, LessonAnswer, LessonChoice, LessonOutcome, LessonResult, LessonsData, LessonsOutcome,
    apply_edit, check_result, check_target,
};
use std::collections::{BTreeMap, BTreeSet};

/// Longest text the person may put in place of a lesson's `new`, in characters.
const MAX_EDITED: usize = 8_000;

/// Longest reply the person may send with a lesson, in characters.
const MAX_COMMENT: usize = 2_000;

impl Engine {
    /// The person's answer to a `lessons` card: each lesson applied to its file as it is now
    /// (with the person's text when they edited it), checked again, and written; or skipped;
    /// or sent back for discussion, which writes nothing either.
    pub(super) async fn answer_lessons(
        &self,
        conv: &Conversation,
        data: &LessonsData,
        answers: &[LessonAnswer],
    ) -> Result<(CardStatus, Option<CardOutcome>), EngineError> {
        check_answers(data, answers)?;
        let context = self.lesson_context(conv).await;
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        let mut outcomes = Vec::with_capacity(answers.len());
        for (lesson, answer) in data.lessons.iter().zip(answers) {
            outcomes.push(
                self.answer_lesson(&context, lesson, answer, &mut texts)
                    .await,
            );
        }
        if let Ok(context) = &context {
            self.write_lessons(&context.folder, &data.lessons, &mut outcomes, &texts)
                .await;
        }
        // Declined only when the person skipped every lesson: one sent for discussion keeps
        // the conversation going, so its card is answered.
        let status = if outcomes.iter().all(|o| o.result == LessonResult::Skipped) {
            CardStatus::Declined
        } else {
            CardStatus::Answered
        };
        Ok((
            status,
            Some(CardOutcome::Lessons(LessonsOutcome { lessons: outcomes })),
        ))
    }

    /// One lesson's outcome: skipped, discussed, or applied in memory to `texts` (failed with
    /// the reason when it no longer applies). The person's text is kept only when it differs:
    /// applied in place of the lesson's, or, for a discussed lesson, kept as their draft (not
    /// blank) for the teacher to read and never written. A skipped lesson drops it.
    async fn answer_lesson(
        &self,
        context: &Result<LessonContext, String>,
        lesson: &Lesson,
        answer: &LessonAnswer,
        texts: &mut BTreeMap<String, String>,
    ) -> LessonOutcome {
        let apply = answer.choice == LessonChoice::Apply;
        let kept = |t: &String| match answer.choice {
            LessonChoice::Apply => true,
            LessonChoice::Discuss => !t.trim().is_empty(),
            LessonChoice::Skip => false,
        };
        let edited = answer.text.clone().filter(|t| *t != lesson.new && kept(t));
        let mut outcome = LessonOutcome {
            result: match answer.choice {
                LessonChoice::Discuss => LessonResult::Discussed,
                LessonChoice::Apply | LessonChoice::Skip => LessonResult::Skipped,
            },
            text: edited.clone(),
            reason: None,
            comment: answer
                .comment
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_owned),
        };
        if !apply {
            return outcome;
        }
        let new = edited.as_deref().unwrap_or(&lesson.new);
        match self.apply_lesson(context, lesson, new, texts).await {
            Ok(()) => outcome.result = LessonResult::Applied,
            Err(e) => {
                outcome.result = LessonResult::Failed;
                outcome.reason = Some(e);
            }
        }
        outcome
    }

    /// Applies `lesson`, with `new` as its text, to its target's text in `texts`.
    async fn apply_lesson(
        &self,
        context: &Result<LessonContext, String>,
        lesson: &Lesson,
        new: &str,
        texts: &mut BTreeMap<String, String>,
    ) -> Result<(), String> {
        let context = context.as_ref().map_err(Clone::clone)?;
        check_target(&lesson.target, &context.targets)?;
        let current = self
            .current_text(&context.folder, &lesson.target, texts)
            .await?;
        let after = apply_edit(&current, &lesson.old, new)?;
        check_result(&lesson.target, &current, &after, context.cap)?;
        texts.insert(lesson.target.clone(), after);
        Ok(())
    }

    /// Writes each file once, after every lesson on it applied in memory. A file that cannot
    /// be written fails each lesson applied to it.
    async fn write_lessons(
        &self,
        folder: &str,
        lessons: &[Lesson],
        outcomes: &mut [LessonOutcome],
        texts: &BTreeMap<String, String>,
    ) {
        let targets: BTreeSet<&String> = lessons.iter().map(|l| &l.target).collect();
        for target in targets {
            let applied_here = |(l, o): (&Lesson, &LessonOutcome)| {
                &l.target == target && o.result == LessonResult::Applied
            };
            if !lessons.iter().zip(outcomes.iter()).any(applied_here) {
                continue;
            }
            let Some(text) = texts.get(target) else {
                continue;
            };
            let Err(e) = self.agent_files.write_text(folder, target, text).await else {
                // The person applied this lesson: its text is no change to tell of.
                self.expect_written(folder, target, text);
                continue;
            };
            for (l, o) in lessons.iter().zip(outcomes.iter_mut()) {
                if applied_here((l, o)) {
                    o.result = LessonResult::Failed;
                    o.reason = Some(format!("{target} could not be written: {e}"));
                }
            }
        }
    }
}

/// One answer per lesson, no edited text past [`MAX_EDITED`], no reply past [`MAX_COMMENT`],
/// and a reply with every lesson sent for discussion: without one the teacher has nothing to
/// answer.
fn check_answers(data: &LessonsData, answers: &[LessonAnswer]) -> Result<(), EngineError> {
    if answers.len() != data.lessons.len() {
        return Err(EngineError::Invalid(format!(
            "answer each of the {} lessons",
            data.lessons.len()
        )));
    }
    let too_long = |a: &LessonAnswer| {
        a.text
            .as_ref()
            .is_some_and(|t| t.chars().count() > MAX_EDITED)
    };
    if answers.iter().any(too_long) {
        return Err(EngineError::Invalid(format!(
            "an edited lesson must be at most {MAX_EDITED} characters"
        )));
    }
    let comment_too_long = |a: &LessonAnswer| {
        a.comment
            .as_ref()
            .is_some_and(|c| c.trim().chars().count() > MAX_COMMENT)
    };
    if answers.iter().any(comment_too_long) {
        return Err(EngineError::Invalid(format!(
            "a reply to a lesson must be at most {MAX_COMMENT} characters"
        )));
    }
    let no_reply = |a: &LessonAnswer| {
        a.choice == LessonChoice::Discuss
            && a.comment.as_deref().is_none_or(|c| c.trim().is_empty())
    };
    if answers.iter().any(no_reply) {
        return Err(EngineError::Invalid(
            "a lesson sent for discussion needs a reply".into(),
        ));
    }
    Ok(())
}
