//! The inputs a preset declares (wiki: Prepared conversations, What changes in a preset): each
//! becomes `input.<name>` in the template. They are checked when a preset is saved or a manifest
//! is read, and [`resolve`] turns the values a start supplies into what the template gets.

mod refs;

pub use refs::{ConversationTitles, conversation_line, conversation_refs, file_path};

use crate::prepared_template::{InputValue, TemplateInfo};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// Most inputs one preset declares.
pub const MAX_INPUTS: usize = 20;

/// Most choices of a `choice` input.
pub const MAX_CHOICES: usize = 50;

/// The longest input name, label, choice, in characters.
pub const MAX_INPUT_NAME_CHARS: usize = 64;

/// The longest text value (a default or a supplied one), in characters.
pub const MAX_INPUT_VALUE_CHARS: usize = 10_000;

/// Most items of a list value.
pub const MAX_LIST_ITEMS: usize = 200;

/// What an input holds, and so the control the Start dialog draws for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum InputKind {
    /// One line; the template gets a string.
    Text,
    /// Several lines; the template gets a string.
    Multi,
    /// One of `choices`; the template gets a string.
    Choice,
    /// Yes or no; the template gets a boolean.
    Bool,
    /// One item per line, blank lines dropped; the template gets a list of strings.
    List,
    /// A file of the workspace; the value and the template's string are its path relative to
    /// the workspace folder, `/`-separated ([`file_path`]). Never its content: no file is read.
    File,
    /// A conversation of the same workspace; the value is its id (`c_…`), the template's
    /// string `"Title" (c_…)` ([`conversation_line`]), never its messages. Takes no default.
    Conversation,
}

/// The default of an input, in the shape of its kind: a boolean for `bool`, a list of lines for
/// `list`, a string for `text`, `multi`, `choice` and `file`. A `conversation` input has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum InputDefault {
    /// A `bool` input's.
    Flag(bool),
    /// A `text`, `multi`, `choice` or `file` input's (a file's: a path [`file_path`] accepts).
    Text(String),
    /// A `list` input's.
    List(Vec<String>),
}

/// One declared input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PresetInput {
    /// Letters, digits and `_`, not starting with a digit, unique in the preset: `input.<name>`.
    pub name: String,
    /// What the dialog shows; absent: the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    /// The kind.
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub kind: InputKind,
    /// The options of a `choice` input, and of no other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub choices: Vec<String>,
    /// The value when the person gives none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default: Option<InputDefault>,
    /// Start needs a value (a `bool` is never empty).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub required: bool,
}

impl PresetInput {
    /// An optional input of `kind`, with no label, choices or default.
    pub fn new(name: impl Into<String>, kind: InputKind) -> Self {
        Self {
            name: name.into(),
            label: None,
            kind,
            choices: Vec::new(),
            default: None,
            required: false,
        }
    }
}

fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.chars().count() <= MAX_INPUT_NAME_CHARS
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "input name {name:?} must be letters, digits and `_`, not starting with a digit, \
             at most {MAX_INPUT_NAME_CHARS} characters"
        ))
    }
}

/// Checks a preset's declared inputs: their names, labels, choices and defaults. The error says
/// which input and what is wrong.
pub fn check_inputs(inputs: &[PresetInput]) -> Result<(), String> {
    if inputs.len() > MAX_INPUTS {
        return Err(format!(
            "{} inputs; at most {MAX_INPUTS} a preset",
            inputs.len()
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for input in inputs {
        check_name(&input.name)?;
        if !seen.insert(input.name.as_str()) {
            return Err(format!("input {:?} is declared twice", input.name));
        }
        check_one(input).map_err(|e| format!("input {:?}: {e}", input.name))?;
    }
    Ok(())
}

fn check_one(input: &PresetInput) -> Result<(), String> {
    if let Some(label) = &input.label
        && (label.trim().is_empty() || label.chars().count() > MAX_INPUT_NAME_CHARS)
    {
        return Err(format!(
            "`label` must be 1 to {MAX_INPUT_NAME_CHARS} characters, not blank"
        ));
    }
    if input.kind == InputKind::Choice {
        let n = input.choices.len();
        if n == 0 || n > MAX_CHOICES {
            return Err(format!("a `choice` input needs 1 to {MAX_CHOICES} choices"));
        }
        let mut seen = std::collections::BTreeSet::new();
        for c in &input.choices {
            if c.trim().is_empty() || c.chars().count() > MAX_INPUT_VALUE_CHARS {
                return Err("a choice is blank or too long".into());
            }
            if !seen.insert(c.as_str()) {
                return Err(format!("the choice {c:?} is listed twice"));
            }
        }
    } else if !input.choices.is_empty() {
        return Err("only a `choice` input has `choices`".into());
    }
    let Some(default) = &input.default else {
        return Ok(());
    };
    if input.kind == InputKind::Conversation {
        // Its value names a conversation of the workspace it starts in: no preset can know one.
        return Err("a `conversation` input takes no `default`".into());
    }
    let fits = match (input.kind, default) {
        (InputKind::Bool, InputDefault::Flag(_)) => true,
        (InputKind::Text | InputKind::Multi | InputKind::File, InputDefault::Text(_)) => true,
        (InputKind::Choice, InputDefault::Text(t)) => t.is_empty() || input.choices.contains(t),
        (InputKind::List, InputDefault::List(_)) => true,
        _ => false,
    };
    if !fits {
        return Err(
            "`default` does not fit the input's `type` (or is not one of `choices`)".into(),
        );
    }
    match default {
        InputDefault::Text(t) if t.chars().count() > MAX_INPUT_VALUE_CHARS => {
            Err("`default` is too long".into())
        }
        InputDefault::Text(t) if input.kind == InputKind::File => file_path(t)
            .map(drop)
            .map_err(|e| format!("`default`: {e}")),
        InputDefault::List(l) if l.len() > MAX_LIST_ITEMS => {
            Err(format!("`default` has more than {MAX_LIST_ITEMS} items"))
        }
        _ => Ok(()),
    }
}

/// Every `input.NAME` the template spells out is declared.
pub fn check_declared(info: &TemplateInfo, inputs: &[PresetInput]) -> Result<(), String> {
    match info
        .input
        .iter()
        .find(|name| !inputs.iter().any(|i| &i.name == *name))
    {
        Some(name) => Err(format!(
            "the template names input.{name}, which the preset does not declare"
        )),
        None => Ok(()),
    }
}

fn lines(items: impl IntoIterator<Item = String>) -> Vec<String> {
    items
        .into_iter()
        .map(|l| l.trim_end_matches('\r').to_owned())
        .filter(|l| !l.trim().is_empty())
        .collect()
}

fn value_of(
    input: &PresetInput,
    v: &Value,
    titles: &ConversationTitles,
) -> Result<InputValue, String> {
    let wrong = |want: &str| Err(format!("input {:?} takes {want}", input.name));
    let named = |e: String| format!("input {:?}: {e}", input.name);
    match input.kind {
        InputKind::Bool => match v {
            Value::Bool(b) => Ok(InputValue::Flag(*b)),
            _ => wrong("true or false"),
        },
        InputKind::List => match v {
            Value::Array(items) => {
                let strings: Option<Vec<String>> = items
                    .iter()
                    .map(|i| i.as_str().map(str::to_owned))
                    .collect();
                match strings {
                    Some(s) => Ok(InputValue::List(lines(s))),
                    None => wrong("a list of strings"),
                }
            }
            Value::String(s) => Ok(InputValue::List(lines(s.lines().map(str::to_owned)))),
            _ => wrong("a list of strings"),
        },
        InputKind::Conversation => match v {
            Value::String(s) if s.trim().is_empty() => Ok(InputValue::Text(String::new())),
            Value::String(s) => conversation_line(s, titles)
                .map(InputValue::Text)
                .map_err(named),
            _ => wrong("a conversation's id"),
        },
        InputKind::Text | InputKind::Multi | InputKind::Choice | InputKind::File => match v {
            Value::String(s) if s.chars().count() <= MAX_INPUT_VALUE_CHARS => {
                if input.kind == InputKind::Choice && !s.is_empty() && !input.choices.contains(s) {
                    return Err(format!(
                        "input {:?} must be one of its choices: {}",
                        input.name,
                        input.choices.join(", ")
                    ));
                }
                if input.kind == InputKind::File {
                    return file_path(s).map(InputValue::Text).map_err(named);
                }
                Ok(InputValue::Text(s.clone()))
            }
            Value::String(_) => wrong(&format!("at most {MAX_INPUT_VALUE_CHARS} characters")),
            _ => wrong("a string"),
        },
    }
}

/// The declared default of `input` as the template gets it: a file's path normalised. A
/// `conversation` input's is an error, as [`check_inputs`] says.
fn default_of(input: &PresetInput) -> Result<Option<InputValue>, String> {
    let Some(default) = &input.default else {
        return Ok(None);
    };
    let named = |e: String| format!("input {:?}: `default`: {e}", input.name);
    Ok(Some(match (input.kind, default) {
        (InputKind::Conversation, _) => {
            return Err(named("a `conversation` input takes none".into()));
        }
        (InputKind::File, InputDefault::Text(t)) => InputValue::Text(file_path(t).map_err(named)?),
        (_, InputDefault::Flag(b)) => InputValue::Flag(*b),
        (_, InputDefault::Text(t)) => InputValue::Text(t.clone()),
        (_, InputDefault::List(l)) => InputValue::List(lines(l.clone())),
    }))
}

fn empty(kind: InputKind) -> InputValue {
    match kind {
        InputKind::Bool => InputValue::Flag(false),
        InputKind::List => InputValue::List(Vec::new()),
        _ => InputValue::Text(String::new()),
    }
}

fn is_empty(v: &InputValue) -> bool {
    match v {
        InputValue::Text(s) => s.trim().is_empty(),
        InputValue::List(l) => l.is_empty(),
        InputValue::Flag(_) => false,
    }
}

/// The values `input.<name>` takes for a start: what `supplied` gives, else the declared
/// default, else empty (`""`, an empty list or `false`, never undefined). `titles` holds the
/// conversations of the start's workspace that its `conversation` inputs name (see
/// [`conversation_refs`]). A value of the wrong type, a choice not listed, a path that leaves
/// the workspace folder, a conversation not in `titles`, a name not declared, or a required
/// input left empty is an error naming the input.
pub fn resolve(
    inputs: &[PresetInput],
    supplied: &BTreeMap<String, Value>,
    titles: &ConversationTitles,
) -> Result<BTreeMap<String, InputValue>, String> {
    let (values, missing) = resolve_all(inputs, supplied, titles)?;
    match missing.first() {
        Some(name) => Err(format!("input {name:?} is required")),
        None => Ok(values),
    }
}

/// [`resolve`] for a preview: a required input left empty is no error but rendered empty,
/// and named in the second list (in declaration order), so the Start dialog can say it.
pub fn resolve_all(
    inputs: &[PresetInput],
    supplied: &BTreeMap<String, Value>,
    titles: &ConversationTitles,
) -> Result<(BTreeMap<String, InputValue>, Vec<String>), String> {
    if let Some(name) = supplied
        .keys()
        .find(|k| !inputs.iter().any(|i| &i.name == *k))
    {
        return Err(format!("the preset declares no input {name:?}"));
    }
    let mut out = BTreeMap::new();
    let mut missing = Vec::new();
    for input in inputs {
        // A value the person gave, even an empty one, beats the default.
        let value = match supplied.get(&input.name) {
            Some(v) => value_of(input, v, titles)?,
            None => default_of(input)?.unwrap_or_else(|| empty(input.kind)),
        };
        if input.required && is_empty(&value) {
            missing.push(input.name.clone());
        }
        out.insert(input.name.clone(), value);
    }
    Ok((out, missing))
}

#[cfg(test)]
mod ref_tests;
#[cfg(test)]
mod tests;
