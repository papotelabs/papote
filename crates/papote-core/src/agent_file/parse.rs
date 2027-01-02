//! One agent file read: the front matter between two `---` lines, parsed as YAML and checked
//! field by field, and the body after it.

use super::filter::{ToolName, map_tool};
use super::{AgentColor, AgentModel, AgentProblem, Tier};
use crate::choice::Effort;
use serde_json::{Map, Value};

/// The fields Papote knows, as Claude Code names them.
const KNOWN: &[&str] = &[
    "name",
    "description",
    "model",
    "effort",
    "tools",
    "disallowedTools",
    "upfrontTools",
    "icon",
    "color",
];

/// The longest agent name.
const MAX_NAME: usize = 64;

/// An agent file that passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAgent {
    /// The bare name.
    pub name: String,
    /// When to use it.
    pub description: String,
    /// `None`: inherits (also for `inherit`).
    pub model: Option<AgentModel>,
    /// `None`: inherits.
    pub effort: Option<Effort>,
    /// The allowlist as Papote names; `None`: every tool.
    pub tools: Option<Vec<String>>,
    /// The denylist as Papote names.
    pub disallowed_tools: Vec<String>,
    /// The tools whose definitions are sent at the start of a request, as Papote names
    /// ([`super::mark_deferred`]); `None`: every tool.
    pub upfront_tools: Option<Vec<String>>,
    /// A bare model id (`claude-opus-4-6`): not a tier, not `provider/model`, so ignored with
    /// a warning and the usual model order applies.
    pub ignored_model: Option<String>,
    /// Unknown keys, sorted.
    pub ignored: Vec<String>,
    /// Tool names with no Papote equivalent, in the order met, once each.
    pub unmapped_tools: Vec<String>,
    /// The Lucide icon the agent wears ([`super::look`]); `None`: derived from its name.
    pub icon: Option<String>,
    /// The colouring the agent wears; `None`: derived from its name.
    pub color: Option<AgentColor>,
    /// Values dropped with a warning (a bad `icon` or `color`), each with its field.
    pub ignored_values: Vec<AgentProblem>,
    /// The instructions, trimmed.
    pub body: String,
}

/// Parses and checks an agent file's text.
pub fn parse(text: &str) -> Result<ParsedAgent, AgentProblem> {
    let (fields, body) = header_and_body(text)?;
    let name = required(&fields, "name")?;
    check_name(&name)?;
    parsed(name, &fields, body)
}

/// Parses and checks an override's text (`.papote/agents/overrides/`): as [`parse`], but its
/// `name` is not read, the agent it replaces keeping its own, so it may be left out. The
/// [`ParsedAgent::name`] is then empty.
pub fn parse_override(text: &str) -> Result<ParsedAgent, AgentProblem> {
    let (fields, body) = header_and_body(text)?;
    parsed(String::new(), &fields, body)
}

/// The header's fields and the body of an agent file's text.
fn header_and_body(text: &str) -> Result<(Map<String, Value>, &str), AgentProblem> {
    let (header, body) = split(text).ok_or_else(|| {
        AgentProblem::file("The file does not start with a header between two --- lines.")
    })?;
    Ok((header_fields(header)?, body))
}

/// Every field but the name checked, into a [`ParsedAgent`] named `name`.
fn parsed(
    name: String,
    fields: &Map<String, Value>,
    body: &str,
) -> Result<ParsedAgent, AgentProblem> {
    let description = required(fields, "description")?;
    let mut unmapped = Vec::new();
    let tools = match fields.get("tools") {
        None | Some(Value::Null) => None,
        Some(v) => Some(tool_list(v, "tools", &mut unmapped)?),
    };
    let disallowed_tools = match fields.get("disallowedTools") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => tool_list(v, "disallowedTools", &mut unmapped)?,
    };
    let upfront_tools = match fields.get("upfrontTools") {
        None | Some(Value::Null) => None,
        Some(v) => Some(tool_list(v, "upfrontTools", &mut unmapped)?),
    };
    let mut ignored: Vec<String> = fields
        .keys()
        .filter(|k| !KNOWN.contains(&k.as_str()))
        .cloned()
        .collect();
    ignored.sort();
    let (model, ignored_model) = model(fields.get("model"))?;
    let look = super::look::look(fields);
    Ok(ParsedAgent {
        name,
        description,
        model,
        ignored_model,
        effort: effort(fields.get("effort"))?,
        tools,
        disallowed_tools,
        upfront_tools,
        ignored,
        unmapped_tools: unmapped,
        icon: look.icon,
        color: look.color,
        ignored_values: look.ignored,
        body: body.trim().to_owned(),
    })
}

/// The header and the body, when the text opens with a `---` line closed by another.
pub(super) fn split(text: &str) -> Option<(&str, &str)> {
    let text = crate::text_file::without_bom(text);
    let mut lines = text.split_inclusive('\n');
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let start = text.find('\n')? + 1;
    let mut at = start;
    for line in lines {
        if line.trim_end() == "---" {
            return Some((&text[start..at], &text[at + line.len()..]));
        }
        at += line.len();
    }
    None
}

pub(super) fn header_fields(header: &str) -> Result<Map<String, Value>, AgentProblem> {
    let value: Value = serde_yaml_ng::from_str(header)
        .map_err(|e| AgentProblem::file(format!("The header is not valid YAML: {e}")))?;
    match value {
        Value::Null => Ok(Map::new()),
        Value::Object(map) => Ok(map),
        _ => Err(AgentProblem::file(
            "The header must be a list of “key: value” lines.",
        )),
    }
}

fn required(fields: &Map<String, Value>, field: &str) -> Result<String, AgentProblem> {
    match fields.get(field) {
        None | Some(Value::Null) => Err(AgentProblem::field(
            field,
            format!("The header has no “{field}”, which is required."),
        )),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_owned()),
        Some(Value::String(_)) => Err(AgentProblem::field(field, format!("“{field}” is empty."))),
        Some(_) => Err(AgentProblem::field(
            field,
            format!("“{field}” must be text."),
        )),
    }
}

/// Lowercase letters, digits, `-` and `_`, starting with a letter or digit: never `.`, so a
/// workspace agent never looks like a plugin's (`git.engineer`).
fn check_name(name: &str) -> Result<(), AgentProblem> {
    let ok = name.len() <= MAX_NAME
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(AgentProblem::field(
            "name",
            format!(
                "“{name}” is not a valid name: use lowercase letters, digits, - and _, at most {MAX_NAME} characters."
            ),
        ))
    }
}

/// The model of the file and the bare model id it names instead, if any. A tier, a Claude
/// Code alias mapped to one, or `provider/model` is a model; `inherit` is none; any other text
/// without a `/` (a Claude Code model id) is kept apart to be ignored with a warning.
fn model(value: Option<&Value>) -> Result<(Option<AgentModel>, Option<String>), AgentProblem> {
    let text = match value {
        None | Some(Value::Null) => return Ok((None, None)),
        Some(Value::String(s)) => s.trim(),
        Some(_) => return Err(AgentProblem::field("model", "“model” must be text.")),
    };
    let tier = |tier| Ok((Some(AgentModel::Tier { tier }), None));
    match text {
        "" | "inherit" => Ok((None, None)),
        "fast" | "haiku" => tier(Tier::Fast),
        "balanced" | "sonnet" => tier(Tier::Balanced),
        "best" | "opus" => tier(Tier::Best),
        _ => match text.split_once('/') {
            Some((provider, model)) if !provider.is_empty() && !model.trim().is_empty() => Ok((
                Some(AgentModel::Exact {
                    provider: provider.to_owned(),
                    model: model.trim().to_owned(),
                }),
                None,
            )),
            None => Ok((None, Some(text.to_owned()))),
            Some(_) => Err(AgentProblem::field(
                "model",
                format!(
                    "“{text}” is not a model: write a tier (fast, balanced, best) or provider/model."
                ),
            )),
        },
    }
}

fn effort(value: Option<&Value>) -> Result<Option<Effort>, AgentProblem> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|_| {
            AgentProblem::field("effort", "“effort” must be low, medium, high or max.")
        }),
    }
}

/// A YAML list of names or Claude Code's comma-separated string, mapped to Papote's names
/// (once each); names with no equivalent go to `unmapped`.
fn tool_list(
    value: &Value,
    field: &str,
    unmapped: &mut Vec<String>,
) -> Result<Vec<String>, AgentProblem> {
    let bad = || AgentProblem::field(field, format!("“{field}” must be a list of tool names."));
    let raw: Vec<String> = match value {
        Value::String(s) => s.split(',').map(|t| t.trim().to_owned()).collect(),
        Value::Array(items) => items
            .iter()
            .map(|i| i.as_str().map(|s| s.trim().to_owned()).ok_or_else(bad))
            .collect::<Result<_, _>>()?,
        _ => return Err(bad()),
    };
    let mut out: Vec<String> = Vec::new();
    for name in raw.into_iter().filter(|n| !n.is_empty()) {
        match map_tool(&name) {
            ToolName::Papote(mapped) => {
                if !out.contains(&mapped) {
                    out.push(mapped);
                }
            }
            ToolName::Unmapped => {
                if !unmapped.contains(&name) {
                    unmapped.push(name);
                }
            }
        }
    }
    Ok(out)
}
