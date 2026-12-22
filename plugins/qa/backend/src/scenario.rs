//! A QA scenario: what the person wants checked, kept as a Markdown file,
//! `.papote/qa/scenarios/<id>.md`:
//!
//! ```text
//! ---
//! name: Sign in
//! script: dev
//! tags: [auth, smoke]
//! proposedBy: agent
//! ---
//! ## Goal
//! <text>
//! ## Steps
//! 1. <step>
//! ## Expected
//! <text>
//! ```
//!
//! The id is the file's name without `.md`: the scenario's name made a slug ([`slug`]). A file is
//! read tolerantly, since a hand edits it (a missing section is empty, a body with no section is
//! the goal, `tags` is a flow or a block list, the steps are numbered or `-` items), and written in
//! exactly the format above ([`Scenario::render`]). What the views and the agent send is checked
//! by [`Input::from_args`] against the limits below.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// The longest a scenario's name may be, in characters.
pub const MAX_NAME: usize = 120;
/// The longest a Runner script's name may be.
pub const MAX_SCRIPT: usize = 60;
/// The most tags a scenario holds.
pub const MAX_TAGS: usize = 10;
/// The longest a tag may be.
pub const MAX_TAG: usize = 30;
/// The longest the goal or the expected text may be.
pub const MAX_TEXT: usize = 4000;
/// The most steps a scenario holds.
pub const MAX_STEPS: usize = 50;
/// The longest a step may be.
pub const MAX_STEP: usize = 500;
/// The longest an id (a slug) may be.
pub const MAX_ID: usize = 60;

/// A scenario as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Scenario {
    pub id: String,
    pub name: String,
    pub script: String,
    pub tags: Vec<String>,
    pub goal: String,
    pub steps: Vec<String>,
    pub expected: String,
    /// Written by the QA agent and not saved by the person since.
    pub proposed: bool,
}

/// The slug of `name`: lower case, each run of other characters one `-`, no `-` at either end, at
/// most [`MAX_ID`] characters. Empty when the name holds no letter or digit.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(MAX_ID);
    slug.trim_end_matches('-').to_owned()
}

/// Whether `id` can be a scenario's file name: what [`slug`] makes, not empty. Only such an id is
/// ever made a file's name.
pub fn check_id(id: &str) -> Result<(), String> {
    let fine = !id.is_empty()
        && id.len() <= MAX_ID
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if fine {
        Ok(())
    } else {
        Err(format!(
            "{id:?} is not a scenario id (lower case letters, digits and `-`, up to {MAX_ID} characters)."
        ))
    }
}

impl Scenario {
    /// The scenario as the views and the agent read it.
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "script": self.script,
            "tags": self.tags,
            "goal": self.goal,
            "steps": self.steps,
            "expected": self.expected,
            "proposed": self.proposed,
        })
    }

    /// The file's text.
    pub fn render(&self) -> String {
        let mut text = format!(
            "---\nname: {}\nscript: {}\ntags: [{}]\n",
            scalar(&self.name),
            scalar(&self.script),
            self.tags.join(", ")
        );
        if self.proposed {
            text.push_str("proposedBy: agent\n");
        }
        text.push_str("---\n## Goal\n");
        push_block(&mut text, &self.goal);
        text.push_str("## Steps\n");
        for (i, step) in self.steps.iter().enumerate() {
            text.push_str(&format!("{}. {step}\n", i + 1));
        }
        text.push_str("## Expected\n");
        push_block(&mut text, &self.expected);
        text
    }

    /// The scenario `id` read from the text of its file. Fails, naming what is wrong, when the
    /// text has no front matter, no name or no script.
    pub fn parse(id: &str, text: &str) -> Result<Scenario, String> {
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (front, body) = split_front(&text)?;
        let front = Front::read(&front);
        let name = front.name.trim().to_owned();
        if name.is_empty() {
            return Err("has no name in its front matter".into());
        }
        if front.script.is_empty() {
            return Err("has no script in its front matter".into());
        }
        let sections = Sections::read(body);
        Ok(Scenario {
            id: id.to_owned(),
            name,
            script: front.script,
            tags: front.tags,
            goal: sections.goal,
            steps: sections.steps,
            expected: sections.expected,
            proposed: front.proposed,
        })
    }
}

fn push_block(text: &mut String, block: &str) {
    if !block.is_empty() {
        text.push_str(block);
        text.push('\n');
    }
}

/// A front matter value, quoted when written plain it would be read as something else.
fn scalar(value: &str) -> String {
    let quote = value.starts_with(['"', '\'', '[']) || value.contains(" #");
    if quote {
        json!(value).to_string()
    } else {
        value.to_owned()
    }
}

fn split_front(text: &str) -> Result<(Vec<&str>, &str), String> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().unwrap_or_default();
    if first.trim_end() != "---" {
        return Err("has no front matter: it must start with a `---` line".into());
    }
    let mut front = Vec::new();
    let mut used = first.len();
    for line in lines {
        used += line.len();
        if line.trim_end() == "---" {
            return Ok((front, text.get(used..).unwrap_or_default()));
        }
        front.push(line.trim_end());
    }
    Err("has a front matter that is never closed by a `---` line".into())
}

#[derive(Default)]
struct Front {
    name: String,
    script: String,
    tags: Vec<String>,
    proposed: bool,
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        return serde_json::from_str(value).unwrap_or_else(|_| value[1..value.len() - 1].into());
    }
    if value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'') {
        return value[1..value.len() - 1].to_owned();
    }
    value.to_owned()
}

/// `value` without a trailing ` # comment`. A quoted value ends at its closing quote, so a ` #`
/// inside the quotes (which [`scalar`] writes) is kept.
fn without_comment(value: &str) -> &str {
    let value = value.trim();
    if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let mut escaped = false;
        for (at, c) in value.char_indices().skip(1) {
            if quote == '"' && escaped {
                escaped = false;
            } else if quote == '"' && c == '\\' {
                escaped = true;
            } else if c == quote {
                return &value[..=at];
            }
        }
    }
    value.find(" #").map_or(value, |at| &value[..at]).trim()
}

impl Front {
    fn read(lines: &[&str]) -> Front {
        let mut front = Front::default();
        let mut in_tags = false;
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if in_tags && let Some(item) = trimmed.strip_prefix('-') {
                front.tags.push(unquote(without_comment(item)));
                continue;
            }
            let Some((key, value)) = trimmed.split_once(':') else {
                continue;
            };
            in_tags = false;
            match key.trim() {
                "name" => front.name = unquote(value),
                "script" => front.script = unquote(without_comment(value)),
                "proposedBy" => {
                    front.proposed = unquote(without_comment(value)).eq_ignore_ascii_case("agent")
                }
                "tags" => {
                    let value = without_comment(value);
                    if let Some(list) = value.strip_prefix('[') {
                        let list = list.strip_suffix(']').unwrap_or(list);
                        front.tags = list.split(',').map(unquote).collect();
                    } else if value.is_empty() {
                        in_tags = true;
                    } else {
                        front.tags = vec![unquote(value)];
                    }
                }
                _ => {}
            }
        }
        front.tags.retain(|t| !t.is_empty());
        front
    }
}

struct Sections {
    goal: String,
    steps: Vec<String>,
    expected: String,
}

/// The section a `## Goal`, `## Steps` or `## Expected` line opens, if `line` is one.
fn heading(line: &str) -> Option<usize> {
    let rest = line.trim().strip_prefix("##")?;
    if rest.starts_with('#') {
        return None;
    }
    ["goal", "steps", "expected"]
        .iter()
        .position(|name| rest.trim().eq_ignore_ascii_case(name))
}

impl Sections {
    fn read(body: &str) -> Sections {
        let mut texts = [String::new(), String::new(), String::new()];
        let mut preamble = String::new();
        let mut current = None;
        for line in body.lines() {
            if let Some(section) = heading(line) {
                current = Some(section);
                continue;
            }
            let into = current.map_or(&mut preamble, |i| &mut texts[i]);
            into.push_str(line);
            into.push('\n');
        }
        let [mut goal, steps, expected] = texts;
        if current.is_none() || !preamble.trim().is_empty() {
            let before = preamble.trim();
            goal = if goal.trim().is_empty() {
                before.to_owned()
            } else {
                format!("{before}\n\n{}", goal.trim())
            };
        }
        Sections {
            goal: goal.trim().to_owned(),
            steps: steps_of(&steps),
            expected: expected.trim().to_owned(),
        }
    }
}

/// The text of an item if `line` starts one (`1. x`, `2) x`, `- x`, `* x`, `+ x`).
fn item_of(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0
        && let Some(rest) = line[digits..].strip_prefix(['.', ')'])
        && (rest.is_empty() || rest.starts_with(char::is_whitespace))
    {
        return Some(rest.trim());
    }
    let rest = line.strip_prefix(['-', '*', '+'])?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// The steps of a section: one per item; a line that starts none goes on to the item before it,
/// or is a step of its own when the section has no item at all.
fn steps_of(text: &str) -> Vec<String> {
    let listed = text.lines().any(|l| item_of(l).is_some());
    let mut steps: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match item_of(line) {
            Some(item) => steps.push(item.to_owned()),
            None if listed && !steps.is_empty() => {
                if let Some(last) = steps.last_mut() {
                    last.push(' ');
                    last.push_str(line);
                }
            }
            None => steps.push(line.to_owned()),
        }
    }
    steps.retain(|s| !s.is_empty());
    steps
}

/// What `saveScenario` and the tool `save_scenario` send, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// The scenario edited; none for a new one.
    pub id: Option<String>,
    pub name: String,
    pub script: String,
    pub tags: Vec<String>,
    pub goal: String,
    pub steps: Vec<String>,
    pub expected: String,
}

fn line_of(key: &str, text: &str, max: usize) -> Result<String, String> {
    let text = text.trim();
    let count = text.chars().count();
    if !(1..=max).contains(&count) {
        return Err(format!("{key} must be 1 to {max} characters"));
    }
    if text.chars().any(char::is_control) {
        return Err(format!("{key} must be one line of plain text"));
    }
    Ok(text.to_owned())
}

fn block_of(key: &str, text: &str) -> Result<String, String> {
    let text = text.replace("\r\n", "\n");
    let text = text.trim();
    if text.chars().count() > MAX_TEXT {
        return Err(format!("{key} is longer than {MAX_TEXT} characters"));
    }
    if text.lines().any(|l| heading(l).is_some()) {
        return Err(format!(
            "{key} holds a line that is a section heading (## Goal, ## Steps, ## Expected)"
        ));
    }
    Ok(text.to_owned())
}

fn list_of<'a>(a: &Args<'a>, key: &str) -> Result<Option<Vec<&'a str>>, String> {
    let Some(value) = a.get(key) else {
        return Ok(None);
    };
    let wrong = || format!("{key} must be a list of texts");
    let list = value.as_array().ok_or_else(wrong)?;
    list.iter()
        .map(|v| v.as_str().ok_or_else(wrong))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

fn read_tags(a: &Args<'_>) -> Result<Vec<String>, String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in list_of(a, "tags")?.unwrap_or_default() {
        let tag = tag.trim();
        if tag.is_empty() || tags.iter().any(|t| t == tag) {
            continue;
        }
        let tag = line_of("a tag", tag, MAX_TAG)?;
        if tag.contains([',', '[', ']', '"', '\'']) {
            return Err(format!(
                "the tag {tag:?} holds a comma, a bracket or a quote: use letters, digits, spaces and `-`"
            ));
        }
        if tag.starts_with('#') || tag.contains(" #") {
            return Err(format!(
                "the tag {tag:?} starts with `#` or holds ` #`, which starts a comment in the file: write it without"
            ));
        }
        tags.push(tag);
    }
    if tags.len() > MAX_TAGS {
        return Err(format!("tags holds more than {MAX_TAGS} entries"));
    }
    Ok(tags)
}

fn read_steps(a: &Args<'_>) -> Result<Vec<String>, String> {
    let list = list_of(a, "steps")?.ok_or("steps is required")?;
    let mut steps = Vec::new();
    for step in list {
        let step = step.split_whitespace().collect::<Vec<_>>().join(" ");
        if step.is_empty() {
            continue;
        }
        if step.chars().count() > MAX_STEP {
            return Err(format!("a step is longer than {MAX_STEP} characters"));
        }
        steps.push(step);
    }
    if steps.len() > MAX_STEPS {
        return Err(format!("steps holds more than {MAX_STEPS} entries"));
    }
    Ok(steps)
}

impl Input {
    /// The arguments, checked. `edit`: `id` is accepted (the views edit a scenario; the agent only
    /// proposes new ones).
    pub fn from_args(args: &Value, edit: bool) -> Result<Input, String> {
        let a = Args::new(args);
        let mut known = vec!["name", "script", "tags", "goal", "steps", "expected"];
        if edit {
            known.push("id");
        }
        a.only(&known)?;
        let id = match a.opt_string("id")? {
            Some(id) if edit => Some(id.to_owned()),
            _ => None,
        };
        Ok(Input {
            id,
            name: line_of("name", a.string("name")?, MAX_NAME)?,
            script: line_of("script", a.string("script")?, MAX_SCRIPT)?,
            tags: read_tags(&a)?,
            goal: block_of("goal", a.string("goal")?)?,
            steps: read_steps(&a)?,
            expected: block_of("expected", a.string("expected")?)?,
        })
    }

    /// The scenario to store: its id is the slug of its name, which must hold a letter or a digit.
    pub fn into_scenario(self, proposed: bool) -> Result<Scenario, String> {
        let id = slug(&self.name);
        if id.is_empty() {
            return Err(
                "name must hold at least one letter or digit: its id is made of them".into(),
            );
        }
        Ok(Scenario {
            id,
            name: self.name,
            script: self.script,
            tags: self.tags,
            goal: self.goal,
            steps: self.steps,
            expected: self.expected,
            proposed,
        })
    }
}

#[cfg(test)]
#[path = "scenario_tests.rs"]
mod tests;
