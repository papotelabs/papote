//! Reading a plugin's list of automations as untrusted (it comes from a file a clone brings):
//! each entry is checked alone, so a bad one is refused with its reason and the others stand.

use super::{
    Automation, MAX_AUTOMATIONS, MAX_EVERY_HOURS, MAX_KEY_UNITS, MAX_PROMPT_CHARS, Trigger,
};
use serde_json::Value;
use std::collections::BTreeSet;

/// Why one entry of a list of automations is refused. [`AutomationRefusal::name`] is the
/// stable name a caller puts in its error (`-32602`); the message is for the person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AutomationRefusal {
    /// Not an automation: a missing field, a wrong type, an unknown effort.
    #[error("not an automation: {0}")]
    Malformed(String),
    /// The key is empty, over [`MAX_KEY_UNITS`], or another entry of the list has it.
    #[error("the key {0:?} is empty, over 200 characters, or listed twice")]
    Key(String),
    /// The prompt is blank or over [`MAX_PROMPT_CHARS`] characters.
    #[error("the prompt has {0} characters: 1 to 4,000 are allowed")]
    Prompt(usize),
    /// The trigger is none of the four kinds, or out of its range.
    #[error("the trigger is refused: {0}")]
    Trigger(String),
    /// The agent is not in the workspace.
    #[error("the agent {0:?} is not in this workspace")]
    UnknownAgent(String),
    /// The list already holds [`MAX_AUTOMATIONS`] valid automations.
    #[error("more than 100 automations for this plugin in this workspace")]
    TooMany,
}

impl AutomationRefusal {
    /// The refusal's stable name, whatever its message.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed",
            Self::Key(_) => "key",
            Self::Prompt(_) => "prompt",
            Self::Trigger(_) => "trigger",
            Self::UnknownAgent(_) => "unknown-agent",
            Self::TooMany => "too-many",
        }
    }
}

/// `HH:MM` as hour and minute: 24-hour, both parts exactly two ASCII digits, so one time has
/// one spelling (and one hash). `None` for anything else (`7:30`, `24:00`, `07:60`).
pub fn parse_time_of_day(at: &str) -> Option<(u8, u8)> {
    let (hour, minute) = at.split_once(':')?;
    let two_digits = |part: &str| {
        (part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u8>().ok())
            .flatten()
    };
    let (hour, minute) = (two_digits(hour)?, two_digits(minute)?);
    (hour < 24 && minute < 60).then_some((hour, minute))
}

impl Trigger {
    /// Refuses a period or a time out of range, with what was expected.
    pub fn check(&self) -> Result<(), AutomationRefusal> {
        match self {
            Self::Manual | Self::Start => Ok(()),
            Self::Every { hours } if (1..=MAX_EVERY_HOURS).contains(hours) => Ok(()),
            Self::Every { hours } => Err(AutomationRefusal::Trigger(format!(
                "every {hours} hours is not 1 to {MAX_EVERY_HOURS}"
            ))),
            Self::Daily { at } if parse_time_of_day(at).is_some() => Ok(()),
            Self::Daily { at } => Err(AutomationRefusal::Trigger(format!(
                "{at:?} is not a time written HH:MM, 00:00 to 23:59"
            ))),
        }
    }
}

impl Automation {
    /// Refuses a prompt or a trigger out of range, and an agent `known_agent` does not know.
    /// The key and the count belong to a list: [`check_list`].
    pub fn check(&self, known_agent: &dyn Fn(&str) -> bool) -> Result<(), AutomationRefusal> {
        let chars = self.prompt.chars().count();
        if self.prompt.trim().is_empty() || chars > MAX_PROMPT_CHARS {
            return Err(AutomationRefusal::Prompt(chars));
        }
        self.trigger.check()?;
        if !known_agent(&self.agent) {
            return Err(AutomationRefusal::UnknownAgent(self.agent.clone()));
        }
        Ok(())
    }
}

/// The key an entry names, when it has one that reads as text: also for an entry refused
/// whole. `None` for an entry that is not an object, or whose `key` is not text: such an entry
/// may stand for any automation of the list.
pub(super) fn entry_key(entry: &Value) -> Option<&str> {
    entry.as_object()?.get("key")?.as_str()
}

/// Reads one entry: the trigger alone first, so a bad one is named as such.
fn read(entry: &Value) -> Result<Automation, AutomationRefusal> {
    if let Some(trigger) = entry.get("trigger") {
        serde_json::from_value::<Trigger>(trigger.clone())
            .map_err(|e| AutomationRefusal::Trigger(e.to_string()))?;
    }
    serde_json::from_value(entry.clone()).map_err(|e| AutomationRefusal::Malformed(e.to_string()))
}

/// A plugin's whole list in one workspace, each entry read and checked alone, in the list's
/// order: the automation, or why that entry is refused. Never the whole list: the valid
/// entries stand. Past [`MAX_AUTOMATIONS`] valid ones, every further entry is refused.
pub fn check_list(
    entries: &[Value],
    known_agent: &dyn Fn(&str) -> bool,
) -> Vec<Result<Automation, AutomationRefusal>> {
    let mut keys = BTreeSet::new();
    entries
        .iter()
        .map(|entry| {
            let automation = read(entry)?;
            automation.check(known_agent)?;
            let too_long = automation.key.encode_utf16().count() > MAX_KEY_UNITS;
            if automation.key.is_empty() || too_long || keys.contains(&automation.key) {
                return Err(AutomationRefusal::Key(automation.key));
            }
            if keys.len() >= MAX_AUTOMATIONS {
                return Err(AutomationRefusal::TooMany);
            }
            keys.insert(automation.key.clone());
            Ok(automation)
        })
        .collect()
}
