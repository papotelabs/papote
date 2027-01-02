//! A manifest's `instructions`: what a plugin asks Papote to tell an agent, each entry written
//! only where its `when` holds (wiki: Plugin manifest). Written under `## Plugin notes` with
//! the plugin's `note`, between the same marks, in the plugin's words
//! ([`crate::plugin::plugin_text::mark_plugin_words`]), never able to override Papote's rules.
//!
//! ```json
//! "instructions": [{ "text": "…", "when": ["tool:git.stage", "git"] }]
//! ```
//!
//! **Strict, unlike a Markdown file's blocks** ([`crate::conditions`]): the author is told at
//! load, so an unknown or malformed term, an empty text, a text or a list over its cap refuses
//! the manifest. A `.md`'s unknown term holds instead, so that a typo there hides nothing.

use crate::card_text::is_hidden;
use crate::conditions::{Condition, Setup, all_hold};
use serde::Deserialize;

/// Most entries of `instructions`: a few rules, not a second guide.
pub const INSTRUCTIONS_MAX: usize = 8;

/// Most characters of one entry's text, as the agent reads it (on one line): the cap of a
/// `note` ([`crate::plugin::plugin_text::NOTE_MAX`]), so an entry says one thing.
pub const INSTRUCTION_MAX: usize = 600;

/// Most characters of all a plugin's entries together: every agent that gets them pays for
/// them at every step.
pub const INSTRUCTIONS_TOTAL_MAX: usize = 1_500;

/// One entry, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInstruction {
    /// The text, on one line (every run of whitespace one space), never blank.
    pub text: String,
    /// Every one must hold for the text to be written; none: always, where the plugin's note
    /// is written.
    pub when: Vec<Condition>,
}

impl PluginInstruction {
    /// Whether it is written in `setup`.
    pub fn applies(&self, setup: &Setup) -> bool {
        all_hold(&self.when, setup)
    }
}

/// One entry as `plugin.json` writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawInstruction {
    text: String,
    #[serde(default)]
    when: Vec<String>,
}

/// Checks `instructions`; the message names the entry and what is wrong.
pub(crate) fn read(raw: Vec<RawInstruction>) -> Result<Vec<PluginInstruction>, String> {
    if raw.len() > INSTRUCTIONS_MAX {
        return Err(format!(
            "instructions: {} entries, at most {INSTRUCTIONS_MAX}",
            raw.len()
        ));
    }
    let mut total = 0;
    let mut out = Vec::with_capacity(raw.len());
    for (i, entry) in raw.into_iter().enumerate() {
        let at = format!("instructions[{i}]");
        let text = entry.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Err(format!("{at}.text is empty"));
        }
        if let Some(c) = text.chars().find(|&c| is_hidden(c)) {
            return Err(format!("{at}.text holds U+{:04X}", u32::from(c)));
        }
        let length = text.chars().count();
        if length > INSTRUCTION_MAX {
            return Err(format!(
                "{at}.text is {length} characters, at most {INSTRUCTION_MAX}"
            ));
        }
        total += length;
        let when = entry
            .when
            .iter()
            .map(|term| {
                strict(term).ok_or_else(|| {
                    format!(
                        "{at}.when: {term:?} is not a term Papote knows: tool:<name or glob>, \
                         plugin:<id> or git"
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        out.push(PluginInstruction { text, when });
    }
    if total > INSTRUCTIONS_TOTAL_MAX {
        return Err(format!(
            "instructions: {total} characters in all, at most {INSTRUCTIONS_TOTAL_MAX}"
        ));
    }
    Ok(out)
}

/// `term` as a condition, well formed: a tool's dotted name or glob (`git.stage`, `git.*`), a
/// plugin id that could be one, or `git`.
fn strict(term: &str) -> Option<Condition> {
    let condition = Condition::parse(term)?;
    let ok = match &condition {
        Condition::Tool(pattern) => {
            pattern.contains(['.', '*'])
                && pattern
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '*'))
        }
        Condition::Plugin(id) => super::names::PluginId::parse(id).is_ok(),
        Condition::Git => true,
    };
    ok.then_some(condition)
}

#[cfg(test)]
#[path = "manifest_instructions_tests.rs"]
mod tests;
