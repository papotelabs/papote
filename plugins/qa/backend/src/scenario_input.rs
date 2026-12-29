//! What `saveScenario` and the tool `save_scenario` send, checked against the limits of
//! [`crate::scenario`], and made a [`Scenario`].

use crate::scenario::{
    MAX_NAME, MAX_SCRIPT, MAX_STEP, MAX_STEPS, MAX_TAG, MAX_TAGS, MAX_TEXT, Scenario, heading, slug,
};
use crate::scenario_dirs::{check_dir, join_id};
use papote_plugin_sdk::Args;
use serde_json::Value;

/// What `saveScenario` and the tool `save_scenario` send, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// The scenario edited; none for a new one.
    pub id: Option<String>,
    /// The folder the scenario goes in (`a/b`, `""` for the top); none: the folder it is in
    /// already, or the top for a new one.
    pub dir: Option<String>,
    pub name: String,
    pub script: String,
    pub tags: Vec<String>,
    pub goal: String,
    pub steps: Vec<String>,
    pub expected: String,
}

/// `text` trimmed, one line of 1 to `max` characters; `key` names it in the error.
pub(crate) fn line_of(key: &str, text: &str, max: usize) -> Result<String, String> {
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
        let mut known = vec!["name", "script", "tags", "goal", "steps", "expected", "dir"];
        if edit {
            known.push("id");
        }
        a.only(&known)?;
        let id = match a.opt_string("id")? {
            Some(id) if edit => Some(id.to_owned()),
            _ => None,
        };
        let dir = a.opt_string("dir")?.map(str::to_owned);
        if let Some(dir) = &dir {
            check_dir(dir)?;
        }
        Ok(Input {
            id,
            dir,
            name: line_of("name", a.string("name")?, MAX_NAME)?,
            script: line_of("script", a.string("script")?, MAX_SCRIPT)?,
            tags: read_tags(&a)?,
            goal: block_of("goal", a.string("goal")?)?,
            steps: read_steps(&a)?,
            expected: block_of("expected", a.string("expected")?)?,
        })
    }

    /// The scenario to store: its id is its folder and the slug of its name, which must hold a
    /// letter or a digit. The id is checked as a whole (its depth).
    pub fn into_scenario(self, proposed: bool) -> Result<Scenario, String> {
        let name_id = slug(&self.name);
        if name_id.is_empty() {
            return Err(
                "name must hold at least one letter or digit: its id is made of them".into(),
            );
        }
        let id = join_id(self.dir.as_deref().unwrap_or(""), &name_id)?;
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
