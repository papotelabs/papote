//! What an unattended run is held to and told (wiki: Automated notes › A run, Unattended
//! runs): the tag of its hidden conversation, the words of its refusals and of its ends, the
//! core tools withheld from it, the block Papote adds to its agent's instructions, and the
//! monthly budget it is checked against before it calls a model.
//!
//! The engine applies them ([`crate::engine::Engine::open_unattended`]); nothing here does IO.

use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use crate::time::{Timestamp, format_day_time};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What a tool call gets instead of the card the approval level would raise: the call is not
/// run, as on a Deny.
pub const UNATTENDED_REFUSAL: &str =
    "Not run: this is an unattended run, and the approval level would ask first.";
/// Why a plugin's own `confirm.ask` is refused (`-32001`) during an unattended run.
pub const NOBODY_ANSWERS: &str = "nobody can answer in an unattended run";
/// The error of a run that was stopped (`automation.stop`, a revoke, a key no longer listed).
pub const STOPPED: &str = "Stopped";
/// The error of a run whose last message holds no text.
pub const EMPTY_ANSWER: &str = "The agent answered nothing";
/// The error of a run that would start past the workspace's monthly budget.
pub const MONTHLY_BUDGET_REACHED: &str = "Monthly budget reached";
/// The most a run's output may be when its plugin names no size, in KB.
pub const DEFAULT_MAX_OUTPUT_KB: u32 = 32;
/// The sizes a plugin may name (`ui-markdown` draws at most 512 KiB); another is brought back
/// into the range.
pub const MAX_OUTPUT_KB_RANGE: std::ops::RangeInclusive<u32> = 1..=512;
/// The most characters of an automation's title kept in its runs' titles.
const TITLE_MAX: usize = 60;
/// The title of the runs of an automation that has none.
const UNTITLED: &str = "Automated note";

/// The core tools an unattended run is never offered and may not call: each raises a card,
/// needs the person's window, starts another agent, or changes the run's own limits.
pub const WITHHELD_TOOLS: &[&str] = &[
    crate::ask::ASK,
    crate::confirm::CONFIRM,
    crate::notify::NOTIFY,
    crate::propose::PROPOSE_PLUGIN,
    crate::link_mcp::LINK_MCP,
    crate::show_secret::SHOW_SECRET,
    crate::show_file::SHOW_FILE,
    crate::permission_tools::REQUEST_PERMISSION,
    crate::request_restart::REQUEST_RESTART,
    crate::window_console_tool::WINDOW_CONSOLE,
    crate::call_agent::CALL_AGENT,
    crate::settings_tool::SET_SETTINGS,
    crate::learn::PROPOSE_LESSON,
];

/// Whether the tool of dotted name `name` is withheld from an unattended run.
pub fn withheld(name: &str) -> bool {
    WITHHELD_TOOLS.contains(&name)
}

/// The error a call of the withheld tool `name` answers (an agent that lists its own tools,
/// as Claude Code does, may still ask for one).
pub fn withheld_text(name: &str) -> String {
    format!("{name} is not available in an unattended run: nobody is there to answer.")
}

/// The automation a hidden conversation is a run of: `automation` in its header. A
/// conversation that has it is listed nowhere and is read only through `conversation/<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationTag {
    /// The plugin that lists the automation.
    pub plugin: PluginId,
    /// The automation's key there (the Dashboard's panel id).
    pub key: String,
}

/// Whether a workspace's monthly budget is spent: asked once, before an unattended run calls
/// a model. The usage and budget feature implements it; until then nothing is ever reached.
#[async_trait]
pub trait MonthBudget: Send + Sync {
    /// Whether `workspace` has reached its budget for the current month.
    async fn reached(&self, workspace: &WorkspaceSlug) -> bool;
}

/// No monthly budget: never reached.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMonthBudget;

#[async_trait]
impl MonthBudget for NoMonthBudget {
    async fn reached(&self, _: &WorkspaceSlug) -> bool {
        false
    }
}

/// The title of a run's conversation: `<the automation's title> · <day and time>` on the
/// clock `offset_seconds` east of UTC. Written by Papote, never by a model.
pub fn run_title(title: &str, at: Timestamp, offset_seconds: i32) -> String {
    let line = title.lines().next().unwrap_or_default().trim();
    let name: String = line.chars().take(TITLE_MAX).collect();
    let name = if name.is_empty() { UNTITLED } else { &name };
    format!("{name} · {}", format_day_time(at.0, offset_seconds))
}

/// The size an output is held to, in KB: what the plugin named, within
/// [`MAX_OUTPUT_KB_RANGE`], else [`DEFAULT_MAX_OUTPUT_KB`].
pub fn output_kb(named: Option<u32>) -> u32 {
    let (least, most) = (*MAX_OUTPUT_KB_RANGE.start(), *MAX_OUTPUT_KB_RANGE.end());
    named.map_or(DEFAULT_MAX_OUTPUT_KB, |kb| kb.clamp(least, most))
}

/// What Papote tells the agent of an unattended run, after its own instructions: that nobody
/// is there, that its last message is the note and how large it may be, the links that open
/// in a note, and its own conversation's id.
pub fn system_block(conversation: &ConversationId, max_output_kb: Option<u32>) -> String {
    let kb = output_kb(max_output_kb);
    format!(
        "## Unattended run\n\
         Papote started this run by itself, for an automated note: no person sent the message \
         below, nobody reads this conversation while it runs, and nothing can be asked. No \
         question, confirmation or approval card can be shown: a tool call the approval level \
         would ask about is refused instead. Work without it, and say in the note what could \
         not be done.\n\n\
         Your last message is the note: its text replaces the note's as it is. Write it in \
         Markdown, complete on its own, with no greeting, question or offer to continue, and \
         keep it under {kb} KB: a longer one is not written at all.\n\n\
         Links that open in a note: `[label](https://…)` and `[label](http://…)`, \
         `[[wiki:Page]]` and `[[wiki:Page#Heading]]`, `[[file:path]]` and \
         `[[file:path#16-17]]`, `[[conversation:<id>]]` and `[[conversation:<id>|label]]`. Any \
         other scheme stays text; HTML and card markup are never drawn.\n\n\
         This run's own conversation is `{conversation}`: write `[[conversation:{conversation}]]` \
         where the reader should be able to open how the note was made."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runs_title_is_the_notes_and_its_local_day_and_time() {
        let at = Timestamp(1_800_000_000_123);
        assert_eq!(run_title("Markets", at, 3600), "Markets · 15 Jan 09:00");
        assert_eq!(run_title("  \n", at, 0), "Automated note · 15 Jan 08:00");
        let long = run_title(&"x".repeat(200), at, 0);
        assert_eq!(long.chars().count(), 60 + " · 15 Jan 08:00".chars().count());
        assert!(run_title("One\nTwo", at, 0).starts_with("One · "));
    }

    #[test]
    fn the_block_names_the_size_the_links_and_the_runs_own_conversation() {
        let Ok(id) = ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV") else {
            panic!("not a conversation id");
        };
        let block = system_block(&id, None);
        assert!(block.contains("under 32 KB"), "{block}");
        assert!(block.contains("[[conversation:c_01ARZ3NDEKTSV4RRFFQ69G5FAV]]"));
        for form in [
            "https://",
            "http://",
            "[[wiki:",
            "[[file:",
            "[[conversation:<id>]]",
        ] {
            assert!(block.contains(form), "{form}");
        }
        assert!(block.contains("nothing can be asked"));
        assert!(system_block(&id, Some(64)).contains("under 64 KB"));
        // A size out of range is brought back into it, never trusted as it is.
        assert_eq!((output_kb(Some(0)), output_kb(Some(9_999))), (1, 512));
    }

    #[test]
    fn the_thirteen_withheld_tools_are_refused() {
        assert_eq!(WITHHELD_TOOLS.len(), 13);
        for name in [
            "papote.ask",
            "papote.call_agent",
            "papote.propose_lesson",
            "papote.show_file",
        ] {
            assert!(withheld(name), "{name}");
        }
        assert!(!withheld("papote.rename") && !withheld("files.read"));
    }
}
