//! Lessons (wiki: Learning from conversations › What it may write): the edits the teacher
//! proposes with `papote.propose_lesson`, the `lessons` card that shows them, and the pure
//! checks the core makes before showing and before writing.
//!
//! A lesson replaces `old` by `new` in one file: `.papote/instructions.md`, read by every
//! agent of the workspace, one of the workspace's own agent files (`.papote/agents/*.md`), the
//! teacher's own override (`.papote/agents/overrides/papote.teacher.md`), the only override
//! a lesson may edit, or a source file the workspace holds ([`LessonTargets`]): the agent file
//! of a plugin read from a local folder inside the workspace, or one of Papote's own shipped
//! files when the workspace is Papote's source. An installed plugin's agent file is never a
//! target: the plugin's update would overwrite it. An edit
//! never touches an agent file's front matter (its `tools` are a grant, and a grant never comes
//! from text), and a file never grows past the workspace's cap.

use crate::agent_file::{AGENTS_DIR, override_path, parse};
use crate::agents::RULES_SOURCE;
use crate::ids::{ConversationId, MessageId};
use crate::learn::TEACHER;
use crate::learn::targets::LessonTargets;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The file every agent of a workspace reads, relative to its folder.
pub const INSTRUCTIONS_FILE: &str = ".papote/instructions.md";

/// Most lessons in one `papote.propose_lesson` call: two good lessons beat ten weak ones.
pub const MAX_LESSONS: usize = 8;

/// Longest one-line finding, in characters.
const MAX_FINDING: usize = 300;

/// Longest `old` or `new`, in characters.
const MAX_EDIT: usize = 8_000;

/// The message a lesson comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LessonSource {
    /// The conversation read.
    pub conversation: ConversationId,
    /// The message in it.
    pub message: MessageId,
}

/// One lesson, as shown on the card: fixed once shown (an edit on the card is in the outcome).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Lesson {
    /// What went wrong, one line: the lesson's heading.
    pub finding: String,
    /// The file it edits, relative to the workspace's folder.
    pub target: String,
    /// Where it was found.
    pub source: LessonSource,
    /// The text replaced; empty: `new` is added at the end of the file.
    pub old: String,
    /// Its replacement; empty: `old` is removed.
    pub new: String,
}

/// `lessons` card data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LessonsData {
    /// The card's heading (`Lessons from "Fix the runner restart"`).
    pub title: String,
    /// At least one.
    pub lessons: Vec<Lesson>,
}

/// The person's choice for one lesson.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum LessonChoice {
    /// Write it.
    Apply,
    /// Leave the file as it is.
    Skip,
    /// Leave the file as it is and have the teacher revisit the lesson: the answer carries
    /// the person's reply (`comment`), which the teacher answers.
    Discuss,
}

/// The person's answer for one lesson, sent with `card.answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LessonAnswer {
    /// Apply, skip or discuss.
    pub choice: LessonChoice,
    /// The person's own text in place of the lesson's `new`, when they edited it. With
    /// [`LessonChoice::Discuss`] it is their draft, shown to the teacher and never written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// The person's reply to the lesson, for the teacher. [`LessonChoice::Discuss`] needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub comment: Option<String>,
}

/// What became of one lesson.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum LessonResult {
    /// Written.
    Applied,
    /// Not written: the person skipped it.
    Skipped,
    /// Not written: the file changed so that it no longer applies, or it broke a rule.
    Failed,
    /// Not written: the person sent it back with a reply, for the teacher to revisit.
    Discussed,
}

/// The saved outcome of one lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LessonOutcome {
    /// What became of it.
    pub result: LessonResult,
    /// The text written in place of `new`, when the person edited it. For a discussed lesson,
    /// the person's draft: never written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// The person's reply, as they sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub comment: Option<String>,
}

/// `lessons` outcome: one entry per lesson, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LessonsOutcome {
    /// One per lesson.
    pub lessons: Vec<LessonOutcome>,
}

/// The arguments of `papote.propose_lesson`, read from the model's input.
pub fn parse_lessons(input: &Value) -> Result<Vec<Lesson>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        lessons: Vec<Lesson>,
    }
    let args: Args =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    if args.lessons.is_empty() {
        return Err("give at least one lesson".into());
    }
    if args.lessons.len() > MAX_LESSONS {
        return Err(format!(
            "at most {MAX_LESSONS} lessons in one call: keep the best"
        ));
    }
    for (i, l) in args.lessons.iter().enumerate() {
        let n = i + 1;
        let finding = l.finding.trim();
        if finding.is_empty() || finding.contains('\n') || finding.chars().count() > MAX_FINDING {
            return Err(format!(
                "lesson {n}: the finding must be one line of at most {MAX_FINDING} characters"
            ));
        }
        if l.old.is_empty() && l.new.trim().is_empty() {
            return Err(format!("lesson {n}: old and new are both empty"));
        }
        if l.old == l.new {
            return Err(format!("lesson {n}: new is the same as old"));
        }
        if l.old.chars().count() > MAX_EDIT || l.new.chars().count() > MAX_EDIT {
            return Err(format!(
                "lesson {n}: old and new must each be at most {MAX_EDIT} characters"
            ));
        }
    }
    Ok(args.lessons)
}

/// Whether `target` is a file a lesson may edit: the instructions file, the Teacher's own
/// override, or one of the workspace's `targets` (its own loaded agent files and the source
/// files it holds).
pub fn check_target(target: &str, targets: &LessonTargets) -> Result<(), String> {
    if target == INSTRUCTIONS_FILE || target == override_path(TEACHER) || targets.holds(target) {
        return Ok(());
    }
    if target.starts_with(&format!("{AGENTS_DIR}/")) {
        return Err(format!(
            "{target} is not one of this workspace's agent files; read them with \
             papote__read_instructions"
        ));
    }
    if crate::agents::SOURCES.contains(&target) {
        return Err(format!(
            "{target} is Papote's own file and this workspace does not hold it (it is not \
             Papote's source): put the lesson in {INSTRUCTIONS_FILE}, and say in your report \
             what Papote's file should say"
        ));
    }
    Err(format!(
        "a lesson may only edit {INSTRUCTIONS_FILE}, a workspace agent file \
         ({AGENTS_DIR}/<name>.md), the Teacher's own override ({}) or a file \
         papote__read_instructions names as a target here (the agent file of a plugin read \
         from a folder of this workspace; Papote's own files when the workspace is its \
         source); any other plugin's agent gets its lesson in {INSTRUCTIONS_FILE}, under a \
         heading naming it",
        override_path(TEACHER)
    ))
}

/// Whether `target` is read as an agent file (a front matter, then a body): every target but
/// the instructions file and Papote's rules, which are plain text.
fn is_agent_file(target: &str) -> bool {
    target != INSTRUCTIONS_FILE && target != RULES_SOURCE
}

/// `current` with `old` replaced by `new`; `old` empty adds `new` at the end, on its own lines.
/// `old` must be found exactly once. A text that ends inside a conditional block
/// ([`crate::conditions`]) has it closed before `new` is added, so the lesson is written for
/// every agent rather than only where that block's terms hold.
pub fn apply_edit(current: &str, old: &str, new: &str) -> Result<String, String> {
    if old.is_empty() {
        let mut out = current.trim_end().to_owned();
        if crate::conditions::ends_in_block(&out) {
            out.push_str("\n<!-- end -->");
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(new.trim_end());
        out.push('\n');
        return Ok(out);
    }
    match occurrences(current, old) {
        1 => Ok(current.replacen(old, new, 1)),
        0 => Err("the text to replace (old) is not in the file as it is now".into()),
        n => Err(format!(
            "the text to replace (old) is in the file {n} times; give more of it"
        )),
    }
}

/// How many times `needle` (not empty) starts in `hay`, overlapping ones counted: `- a\n- a`
/// is twice in `- a\n- a\n- a`, so an edit of it is ambiguous.
fn occurrences(hay: &str, needle: &str) -> usize {
    let mut count = 0;
    let mut from = 0;
    while let Some(at) = hay[from..].find(needle) {
        count += 1;
        let start = from + at;
        from = start + hay[start..].chars().next().map_or(1, char::len_utf8);
    }
    count
}

/// The checks on a file's new text: under `cap` bytes, or no larger than before for a file
/// already over it; for the instructions file and the rules, no block of theirs broken (no
/// more faults than before, [`crate::conditions::block_faults`]); for an agent file, still
/// loading and with the same front matter.
pub fn check_result(target: &str, before: &str, after: &str, cap: usize) -> Result<(), String> {
    if after.len() > cap && after.len() > before.len() {
        return Err(format!(
            "over the size limit: {} bytes, at most {cap}. Condense: merge or remove rules \
             rather than add",
            after.len()
        ));
    }
    if !is_agent_file(target) {
        let faults = crate::conditions::block_faults(after);
        if faults.len() > crate::conditions::block_faults(before).len() {
            return Err(format!(
                "the edit breaks a `<!-- when … -->` block: {}. Keep each block's `when` and \
                 `<!-- end -->` lines together",
                faults.join("; ")
            ));
        }
        return Ok(());
    }
    if front_matter(before) != front_matter(after) {
        return Err(
            "a lesson may not change an agent file's front matter (its name, model or tools): \
             edit its body only"
                .into(),
        );
    }
    parse(after)
        .map(|_| ())
        .map_err(|p| format!("the agent file would no longer load: {}", p.message))
}

/// The front matter of an agent file, `---` lines included; `None` when it has none.
fn front_matter(text: &str) -> Option<&str> {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let offset = text.len() - rest.len();
    let end = rest.find("\n---")?;
    Some(&text[..offset + end + 4])
}

/// The tool's result once the person answered: one line per lesson, the person's reply at
/// its end (a discussed lesson's draft on the next line), then what the teacher does next
/// with the discussed ones.
pub fn result_text(data: &LessonsData, outcome: &LessonsOutcome) -> String {
    let mut lines: Vec<String> = data
        .lessons
        .iter()
        .zip(&outcome.lessons)
        .enumerate()
        .map(|(i, (lesson, o))| {
            let n = i + 1;
            let line = match o.result {
                LessonResult::Applied if o.text.is_some() => format!(
                    "Lesson {n} ({}): applied, with the person's edit: {}",
                    lesson.target,
                    o.text.as_deref().unwrap_or_default()
                ),
                LessonResult::Applied => format!("Lesson {n} ({}): applied.", lesson.target),
                LessonResult::Skipped => format!("Lesson {n}: skipped by the person."),
                LessonResult::Failed => format!(
                    "Lesson {n}: not written: {}",
                    o.reason.as_deref().unwrap_or("it no longer applies")
                ),
                LessonResult::Discussed => format!(
                    "Lesson {n} ({}): not written: the person wants to discuss it.",
                    lesson.target
                ),
            };
            let line = match &o.comment {
                Some(c) => format!("{line} The person replied: {c}"),
                None => line,
            };
            match (o.result, &o.text) {
                (LessonResult::Discussed, Some(draft)) => {
                    format!("{line}\nThe person's draft of lesson {n}, not written either: {draft}")
                }
                _ => line,
            }
        })
        .collect();
    let any = |result: LessonResult| outcome.lessons.iter().any(|o| o.result == result);
    if any(LessonResult::Discussed) {
        lines.push(ANSWER_THE_DISCUSSED.into());
    }
    if any(LessonResult::Applied) {
        lines.push(APPLIES_FROM_NEXT_STEP.into());
    }
    lines.join("\n")
}

/// What the tool's result asks of the teacher when a lesson came back for discussion: the
/// card is closed, so a revised lesson needs a new call.
pub const ANSWER_THE_DISCUSSED: &str = "For each lesson the person wants to discuss: answer \
     their reply, then, if the lesson still holds, propose it revised in a new \
     papote__propose_lesson call; if not, say why you drop it.";

/// What the card and the tool's result say of an applied lesson (decision 11).
pub const APPLIES_FROM_NEXT_STEP: &str =
    "Applied lessons reach running conversations from their next step.";

/// The card's plain text, where it cannot be drawn.
pub fn fallback(data: &LessonsData) -> String {
    let mut out = format!("{} ({} found)", data.title, data.lessons.len());
    for (i, l) in data.lessons.iter().enumerate() {
        out.push_str(&format!("\n{}. {} [{}]", i + 1, l.finding, l.target));
        for line in l.old.lines() {
            out.push_str(&format!("\n  - {line}"));
        }
        for line in l.new.lines() {
            out.push_str(&format!("\n  + {line}"));
        }
    }
    out
}

#[cfg(test)]
#[path = "lesson_tests.rs"]
mod tests;
