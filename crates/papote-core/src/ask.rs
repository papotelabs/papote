//! `papote.ask`: its schema, the checks on its input, the checks on the person's answer, and
//! the result text the model gets.

use crate::card::{Question, QuestionAnswer, QuestionData};
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const ASK: &str = "papote.ask";

/// The tool's description for the model.
pub const ASK_DESCRIPTION: &str = "Ask the person one to four questions, each with two to four \
options (recommended first). The turn waits for the answer, which is this call's result. The \
person can always type another answer and notes.";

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

/// Checks the person's answers against the questions shown. The error text goes to the shell.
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
    check_typed_lengths(i, a)?;
    let typed =
        a.other.as_deref().is_some_and(|t| !t.trim().is_empty()) || !a.attachments.is_empty();
    if a.selected.is_empty() && !typed {
        return Err(format!(
            "question {i} has no choice: choose, type or dismiss"
        ));
    }
    Ok(())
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

/// Whether the person dismissed every question (the card is then `declined`).
pub fn all_dismissed(answers: &[QuestionAnswer]) -> bool {
    answers.iter().all(|a| a.dismissed)
}

/// The tool result: one line per question (`Header: choice`, typed text, notes, `dismissed`).
pub fn answer_text(data: &QuestionData, answers: &[QuestionAnswer]) -> String {
    let mut lines = Vec::with_capacity(answers.len());
    for (q, a) in data.questions.iter().zip(answers) {
        if a.dismissed {
            lines.push(format!("{}: dismissed", q.header));
            continue;
        }
        let mut parts: Vec<String> = a.selected.clone();
        if let Some(other) = a.other.as_deref().filter(|t| !t.trim().is_empty()) {
            parts.push(format!("typed {other:?}"));
        }
        let mut line = format!("{}: {}", q.header, parts.join(", "));
        if let Some(notes) = a.notes.as_deref().filter(|t| !t.trim().is_empty()) {
            line.push_str(&format!(". Notes: {notes:?}"));
        }
        lines.push(line);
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
mod tests {
    use super::*;

    fn input() -> Value {
        json!({ "questions": [
            { "question": "Which database?", "header": "Database",
              "options": [ { "label": "SQLite", "description": "One file" },
                           { "label": "Postgres", "description": "A server" } ] },
            { "question": "Cache?", "header": "Cache", "multiSelect": true,
              "options": [ { "label": "Redis", "description": "r" },
                           { "label": "Memory", "description": "m" } ] },
            { "question": "Where to host?", "header": "Hosting",
              "options": [ { "label": "Fly", "description": "f" },
                           { "label": "VPS", "description": "v" } ] }
        ] })
    }

    fn answer(index: u32) -> QuestionAnswer {
        QuestionAnswer {
            index,
            selected: vec![],
            other: None,
            notes: None,
            dismissed: false,
            attachments: vec![],
        }
    }

    #[test]
    fn an_attachment_alone_answers_and_a_dismissed_answer_takes_none() {
        let data = parse_ask(&input()).unwrap();
        let id = crate::ids::AttachmentId::parse(&format!("a_{:026}", 1)).unwrap();
        let mut answers = vec![answer(0), answer(1), answer(2)];
        for a in &mut answers {
            a.attachments = vec![id.clone()];
        }
        assert!(check_answers(&data, &answers).is_ok());
        answers[1].dismissed = true;
        assert!(
            check_answers(&data, &answers)
                .unwrap_err()
                .contains("no attachment")
        );
    }

    #[test]
    fn accepts_a_valid_call() {
        let data = parse_ask(&input()).unwrap();
        assert_eq!(data.questions.len(), 3);
        assert!(data.questions[1].multi_select);
    }

    #[test]
    fn refuses_unknown_fields_and_limits() {
        let mut extra = input();
        extra["questions"][0]["colour"] = json!("red");
        assert!(parse_ask(&extra).is_err());

        let mut long = input();
        long["questions"][0]["header"] = json!("a header too long");
        assert!(parse_ask(&long).unwrap_err().contains("header"));

        let mut one = input();
        one["questions"][0]["options"] = json!([{ "label": "A", "description": "a" }]);
        assert!(parse_ask(&one).unwrap_err().contains("options"));

        let mut twice = input();
        twice["questions"][0]["options"][1]["label"] = json!("SQLite");
        assert!(parse_ask(&twice).unwrap_err().contains("twice"));

        assert!(parse_ask(&json!({ "questions": [] })).is_err());
    }

    #[test]
    fn formats_the_result_as_the_wiki_shows() {
        let data = parse_ask(&input()).unwrap();
        let mut a0 = answer(0);
        a0.selected = vec!["SQLite".into()];
        let mut a1 = answer(1);
        a1.other = Some("none for now".into());
        a1.notes = Some("revisit after the first release".into());
        let mut a2 = answer(2);
        a2.dismissed = true;
        let answers = vec![a0, a1, a2];
        check_answers(&data, &answers).unwrap();
        assert_eq!(
            answer_text(&data, &answers),
            "Database: SQLite\n\
             Cache: typed \"none for now\". Notes: \"revisit after the first release\"\n\
             Hosting: dismissed"
        );
        assert!(!all_dismissed(&answers));
    }

    #[test]
    fn checks_answers() {
        let data = parse_ask(&input()).unwrap();
        let mut bad = vec![answer(0), answer(1), answer(2)];
        bad[0].selected = vec!["Mongo".into()];
        assert!(check_answers(&data, &bad).is_err());
        bad[0].selected = vec!["SQLite".into(), "Postgres".into()];
        assert!(
            check_answers(&data, &bad)
                .unwrap_err()
                .contains("one choice")
        );
        assert!(check_answers(&data, &[answer(0)]).is_err());
        let empty = vec![answer(0), answer(1), answer(2)];
        assert!(
            check_answers(&data, &empty)
                .unwrap_err()
                .contains("no choice")
        );
    }

    #[test]
    fn fallback_lists_labels_or_headers() {
        let data = parse_ask(&input()).unwrap();
        assert_eq!(fallback(&data), "Questions: 3: Database, Cache, Hosting");
        let one = QuestionData {
            questions: vec![data.questions[0].clone()],
        };
        assert_eq!(
            fallback(&one),
            "Question: Which database? (SQLite, Postgres, Other)"
        );
    }

    #[test]
    fn hostile_calls_are_refused_with_the_field_they_break() {
        let edited = |edit: &dyn Fn(&mut Value)| {
            let mut v = input();
            edit(&mut v);
            parse_ask(&v).unwrap_err()
        };
        type Case<'a> = (&'a dyn Fn(&mut Value), &'a str);
        let cases: [Case<'_>; 9] = [
            (&|v| v["questions"] = json!([]), "1 to 4 entries"),
            (
                &|v| {
                    let q = v["questions"][0].clone();
                    v["questions"] = json!([q.clone(), q.clone(), q.clone(), q.clone(), q]);
                },
                "1 to 4 entries",
            ),
            (
                &|v| v["questions"][0]["question"] = json!(" \n\t"),
                "questions[0].question",
            ),
            // A blank chip label would show an empty chip.
            (
                &|v| v["questions"][1]["header"] = json!("   "),
                "questions[1].header",
            ),
            (
                &|v| v["questions"][2]["header"] = json!("é".repeat(13)),
                "questions[2].header",
            ),
            (
                &|v| v["questions"][0]["options"] = json!([{ "label": "A", "description": "a" }]),
                "questions[0].options must",
            ),
            (
                &|v| v["questions"][0]["options"][1]["description"] = json!(" "),
                "questions[0].options[1] needs",
            ),
            (
                &|v| v["questions"][0]["options"][1]["label"] = json!("SQLite"),
                "questions[0] has the label \"SQLite\" twice",
            ),
            (&|v| v["questions"][0]["extra"] = json!(1), "invalid params"),
        ];
        for (edit, says) in cases {
            let e = edited(edit);
            assert!(e.contains(says), "{says}: {e}");
        }
        for not_an_object in [
            json!(null),
            json!("ask"),
            json!([1]),
            json!({ "questions": "x" }),
        ] {
            assert!(parse_ask(&not_an_object).is_err(), "{not_an_object}");
        }
        // Twelve characters, not bytes: a header of twelve accented letters fits.
        let mut v = input();
        v["questions"][0]["header"] = json!("é".repeat(12));
        assert!(parse_ask(&v).is_ok());
    }

    #[test]
    fn hostile_answers_are_refused() {
        let data = parse_ask(&input()).unwrap();
        let typed_blank = {
            let mut a = vec![answer(0), answer(1), answer(2)];
            for x in &mut a {
                x.other = Some("  ".into());
            }
            a
        };
        assert!(
            check_answers(&data, &typed_blank)
                .unwrap_err()
                .contains("no choice")
        );
        let swapped = vec![answer(1), answer(0), answer(2)];
        assert!(
            check_answers(&data, &swapped)
                .unwrap_err()
                .contains("index")
        );
        let too_many = vec![answer(0), answer(1), answer(2), answer(3)];
        assert!(
            check_answers(&data, &too_many)
                .unwrap_err()
                .contains("expected 3")
        );
        // A label chosen twice, or typed text past the bound.
        let mut twice = vec![answer(0), answer(1), answer(2)];
        twice[1].selected = vec!["Redis".into(), "Redis".into()];
        twice[0].selected = vec!["Postgres".into()];
        twice[2].selected = vec!["Fly".into()];
        assert!(check_answers(&data, &twice).unwrap_err().contains("twice"));
        twice[1].selected = vec!["Redis".into()];
        assert!(check_answers(&data, &twice).is_ok());
        twice[2].notes = Some("x".repeat(TYPED_MAX + 1));
        assert!(check_answers(&data, &twice).unwrap_err().contains("notes"));
        // A dismissed answer is not read further.
        let mut dismissed = vec![answer(0), answer(1), answer(2)];
        for a in &mut dismissed {
            a.dismissed = true;
            a.selected = vec!["Mongo".into()];
        }
        assert!(check_answers(&data, &dismissed).is_ok());
        assert_eq!(
            answer_text(&data, &dismissed),
            "Database: dismissed\nCache: dismissed\nHosting: dismissed"
        );
    }
}
