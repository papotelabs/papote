//! `papote.ask`: its schema, the checks on its input, the checks on the person's answer, and
//! the result text the model gets.

use crate::card::{Question, QuestionAnswer, QuestionData};
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const ASK: &str = "papote.ask";

/// The tool's description for the model.
pub const ASK_DESCRIPTION: &str = "Ask the person one to four questions, each with two to four \
options (recommended first). First write, in the same turn, the message the person needs in order \
to choose: the card shows only the questions and options. The turn waits for the answer, which is \
this call's result. The person can always type another answer and notes, or leave a question \
\"not answered\".";

/// Most characters the person may type in an answer's "Other" or its notes: each goes into the
/// model's history, so an answer stays bounded.
pub const TYPED_MAX: usize = 4_000;

/// The `inputSchema` of `papote.ask` (JSON Schema, no extra properties).
pub fn ask_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["questions"],
        "properties": {
            "questions": {
                "type": "array", "minItems": 1, "maxItems": 4,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["question", "header", "options"],
                    "properties": {
                        "question": { "type": "string", "minLength": 1,
                            "description": "Complete question, ending with a question mark." },
                        "header": { "type": "string", "minLength": 1, "maxLength": 12,
                            "description": "Chip label." },
                        "multiSelect": { "type": "boolean", "default": false },
                        "options": {
                            "type": "array", "minItems": 2, "maxItems": 4,
                            "description": "Recommended first. Do not add an 'Other' option.",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["label", "description"],
                                "properties": {
                                    "label": { "type": "string", "minLength": 1 },
                                    "description": { "type": "string", "minLength": 1 },
                                    "preview": { "type": "string" }
                                }
                            }
                        }
                    }
                }
            }
        }
    })
}

/// Reads and checks the arguments of a `papote.ask` call. The error text goes to the model.
pub fn parse_ask(input: &Value) -> Result<QuestionData, String> {
    let data: QuestionData =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    if !(1..=4).contains(&data.questions.len()) {
        return Err("invalid params: questions must hold 1 to 4 entries".into());
    }
    for (i, q) in data.questions.iter().enumerate() {
        check_question(q).map_err(|e| format!("invalid params: questions[{i}]{e}"))?;
    }
    Ok(data)
}

/// One question of a `papote.ask` call; the error starts with the field it names.
fn check_question(q: &Question) -> Result<(), String> {
    if q.question.trim().is_empty() {
        return Err(".question is empty".into());
    }
    let header_len = q.header.chars().count();
    if q.header.trim().is_empty() || !(1..=12).contains(&header_len) {
        return Err(".header must be 1 to 12 characters".into());
    }
    if !(2..=4).contains(&q.options.len()) {
        return Err(".options must hold 2 to 4 entries".into());
    }
    for (j, o) in q.options.iter().enumerate() {
        if o.label.trim().is_empty() || o.description.trim().is_empty() {
            return Err(format!(".options[{j}] needs a label and a description"));
        }
        if q.options[..j].iter().any(|p| p.label == o.label) {
            return Err(format!(" has the label {:?} twice", o.label));
        }
    }
    Ok(())
}

/// The line `answer_text` adds when the person typed words of their own: agents tended to go on
/// with tool calls and never answer a question written in "Other" or the notes.
const TYPED_HINT: &str = "The person typed their own words above: if they hold a question \
or a request, answer it in a message before anything else.";

/// Checks the person's answers against the questions shown. The error text goes to the shell.
///
/// A question left blank (no choice, no typed text, not dismissed) is valid and comes back
/// `not answered`; an answer that says nothing at all, on no question, is refused.
pub fn check_answers(data: &QuestionData, answers: &[QuestionAnswer]) -> Result<(), String> {
    if answers.len() != data.questions.len() {
        return Err(format!(
            "expected {} answers, got {}",
            data.questions.len(),
            answers.len()
        ));
    }
    for (i, (q, a)) in data.questions.iter().zip(answers).enumerate() {
        check_answer(i, q, a)?;
    }
    if !answers.iter().any(says_something) {
        return Err("nothing answered: choose, type or dismiss a question".into());
    }
    Ok(())
}

/// The answer `a` to question `i`, `q`, checked.
fn check_answer(i: usize, q: &Question, a: &QuestionAnswer) -> Result<(), String> {
    if a.index as usize != i {
        return Err(format!("answer {i} has index {}", a.index));
    }
    if a.dismissed {
        if !a.attachments.is_empty() {
            return Err(format!("question {i} is dismissed: it takes no attachment"));
        }
        return Ok(());
    }
    if !q.multi_select && a.selected.len() > 1 {
        return Err(format!("question {i} takes one choice"));
    }
    if let Some(bad) = a
        .selected
        .iter()
        .find(|l| !q.options.iter().any(|o| &o.label == *l))
    {
        return Err(format!("question {i} has no option {bad:?}"));
    }
    if let Some((j, twice)) = a
        .selected
        .iter()
        .enumerate()
        .find(|(j, l)| a.selected[..*j].contains(l))
    {
        return Err(format!("question {i} chooses {twice:?} twice (at {j})"));
    }
    check_typed_lengths(i, a)
}

/// The typed text and notes of the answer to question `i`, within [`TYPED_MAX`].
fn check_typed_lengths(i: usize, a: &QuestionAnswer) -> Result<(), String> {
    for (field, text) in [("other", &a.other), ("notes", &a.notes)] {
        if text
            .as_deref()
            .is_some_and(|t| t.chars().count() > TYPED_MAX)
        {
            return Err(format!(
                "question {i}: {field} is over {TYPED_MAX} characters"
            ));
        }
    }
    Ok(())
}

/// `text` when it holds more than blanks.
fn filled(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|t| !t.trim().is_empty())
}

/// Whether the person typed words of their own in this answer ("Other" or notes).
fn typed_words(a: &QuestionAnswer) -> bool {
    !a.dismissed && (filled(&a.other).is_some() || filled(&a.notes).is_some())
}

/// Whether this answer says anything: dismissed, a choice, typed text, notes or an image.
fn says_something(a: &QuestionAnswer) -> bool {
    a.dismissed || !a.selected.is_empty() || typed_words(a) || !a.attachments.is_empty()
}

/// Whether the person dismissed every question (the card is then `declined`).
pub fn all_dismissed(answers: &[QuestionAnswer]) -> bool {
    answers.iter().all(|a| a.dismissed)
}

/// The tool result: one line per question (`Header: choice`, typed text, notes, `dismissed` or
/// `not answered`), then [`TYPED_HINT`] when the person typed words of their own.
pub fn answer_text(data: &QuestionData, answers: &[QuestionAnswer]) -> String {
    let mut lines = Vec::with_capacity(answers.len() + 1);
    for (q, a) in data.questions.iter().zip(answers) {
        if a.dismissed {
            lines.push(format!("{}: dismissed", q.header));
            continue;
        }
        let mut parts: Vec<String> = a.selected.clone();
        if let Some(other) = filled(&a.other) {
            parts.push(format!("typed {other:?}"));
        }
        if parts.is_empty() {
            parts.push(match a.attachments.len() {
                0 => "not answered".into(),
                1 => "1 image".into(),
                n => format!("{n} images"),
            });
        }
        let mut line = format!("{}: {}", q.header, parts.join(", "));
        if let Some(notes) = filled(&a.notes) {
            line.push_str(&format!(". Notes: {notes:?}"));
        }
        lines.push(line);
    }
    if answers.iter().any(typed_words) {
        lines.push(TYPED_HINT.into());
    }
    lines.join("\n")
}

/// The card's plain-text fallback.
pub fn fallback(data: &QuestionData) -> String {
    match data.questions.as_slice() {
        [q] => {
            let labels: Vec<&str> = q.options.iter().map(|o| o.label.as_str()).collect();
            format!("Question: {} ({}, Other)", q.question, labels.join(", "))
        }
        qs => {
            let headers: Vec<&str> = qs.iter().map(|q| q.header.as_str()).collect();
            format!("Questions: {}: {}", qs.len(), headers.join(", "))
        }
    }
}

#[cfg(test)]
#[path = "ask_tests.rs"]
mod tests;
