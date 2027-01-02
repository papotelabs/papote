//! `instructions` in `plugin.json`: absent, good, and each refusal, with a message that names
//! the entry.

use super::{INSTRUCTION_MAX, INSTRUCTIONS_MAX, INSTRUCTIONS_TOTAL_MAX, PluginInstruction};
use crate::conditions::{Condition, Setup};
use crate::plugin::manifest::{Manifest, ManifestError, parse};
use serde_json::{Value, json};

fn with(instructions: Value) -> Result<Manifest, ManifestError> {
    parse(
        &json!({
            "id": "demo", "name": "Demo", "version": "1.0.0", "api": 1,
            "note": "Rolls dice.",
            "instructions": instructions,
        })
        .to_string(),
    )
}

fn refused(instructions: Value) -> String {
    match with(instructions) {
        Err(ManifestError::Invalid(why)) | Err(ManifestError::Syntax(why)) => why,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn a_manifest_without_instructions_has_none() {
    let m = parse(
        &json!({ "id": "demo", "name": "Demo", "version": "1.0.0", "api": 1, "note": "N." })
            .to_string(),
    )
    .unwrap();
    assert!(m.instructions.is_empty());
    assert_eq!(m.note.as_deref(), Some("N."));
}

#[test]
fn good_entries_are_read_on_one_line_with_their_conditions_in_order() {
    let m = with(json!([
        { "text": "Pull where the person works.\n  Keep their changes.", "when": ["tool:git.stage", "git"] },
        { "text": "Always." },
        { "text": "With the wiki.", "when": ["plugin:wiki", "tool:wiki.*"] },
    ]))
    .unwrap();
    assert_eq!(
        m.instructions,
        vec![
            PluginInstruction {
                text: "Pull where the person works. Keep their changes.".into(),
                when: vec![Condition::Tool("git.stage".into()), Condition::Git],
            },
            PluginInstruction {
                text: "Always.".into(),
                when: vec![],
            },
            PluginInstruction {
                text: "With the wiki.".into(),
                when: vec![
                    Condition::Plugin("wiki".into()),
                    Condition::Tool("wiki.*".into())
                ],
            },
        ]
    );
    assert!(m.instructions[1].applies(&Setup::default()));
    assert!(!m.instructions[0].applies(&Setup::offering(["git.stage"])));
}

#[test]
fn an_unknown_or_malformed_term_is_refused() {
    for term in [
        "tol:git.stage",
        "gits",
        "tool:",
        "tool:git stage",
        "tool:git",
        "tool:git.st$ge",
        "plugin:Not_An_Id",
        "level:autonomous",
    ] {
        let why = refused(json!([{ "text": "T.", "when": [term] }]));
        assert!(why.contains("instructions[0].when"), "{term}: {why}");
        assert!(why.contains("tool:<name or glob>"), "{term}: {why}");
    }
}

#[test]
fn an_empty_text_a_hidden_character_or_an_unknown_key_is_refused() {
    assert!(refused(json!([{ "text": "  \n " }])).contains("instructions[0].text is empty"));
    let bidi = format!("Fine {} text", '\u{202E}');
    assert!(
        refused(json!([{ "text": "A." }, { "text": bidi }]))
            .contains("instructions[1].text holds U+202E")
    );
    assert!(refused(json!([{ "text": "A.", "if": ["git"] }])).contains("unknown field"));
    assert!(refused(json!([{ "when": ["git"] }])).contains("missing field"));
}

/// New or changed instructions reach agents as a new note does: an update that has them is a
/// power change, left for the person.
#[test]
fn changed_instructions_are_a_power_change() {
    use crate::plugin::install_powers::PowerChanges;
    let one = with(json!([{ "text": "One." }])).unwrap();
    let two = with(json!([{ "text": "Two." }])).unwrap();
    assert!(!PowerChanges::between(&one, Some(&one)).note_changed);
    assert!(PowerChanges::between(&two, Some(&one)).note_changed);
    let none = with(json!([])).unwrap();
    assert!(PowerChanges::between(&one, Some(&none)).note_changed);
}

#[test]
fn a_text_or_a_list_over_its_cap_is_refused() {
    let long = "a".repeat(INSTRUCTION_MAX + 1);
    let why = refused(json!([{ "text": long }]));
    assert!(why.contains(&format!("at most {INSTRUCTION_MAX}")), "{why}");
    assert!(with(json!([{ "text": "a".repeat(INSTRUCTION_MAX) }])).is_ok());
    let many: Vec<Value> = (0..=INSTRUCTIONS_MAX)
        .map(|_| json!({ "text": "T." }))
        .collect();
    assert!(refused(Value::Array(many)).contains(&format!("at most {INSTRUCTIONS_MAX}")));
    let third = INSTRUCTIONS_TOTAL_MAX / 3 + 1;
    let whole: Vec<Value> = (0..3)
        .map(|_| json!({ "text": "b".repeat(third) }))
        .collect();
    let why = refused(Value::Array(whole));
    assert!(
        why.contains(&format!("at most {INSTRUCTIONS_TOTAL_MAX}")),
        "{why}"
    );
}
