//! The `## Permissions` section of an agent's instructions in a workspace: what the
//! conversation's approval level does, then what holds at every level. Pure.
//!
//! The prose is `permissions.md` ([`PERMISSIONS_FILE`]), written for the step's setup
//! ([`crate::conditions`]) with two terms of its own: `level:never-asks` (no row of the level
//! asks, [`ApprovalLevel::never_asks`]) and `level:autonomous` (it lets every everyday act
//! through, [`ApprovalLevel::asks_nothing`]). Its line `{level}` becomes the level's own
//! sentence, read from its rows, never from its name or id: the person edits levels and makes
//! their own, so the rows are what it does. The rows are said in the order a level answers from
//! them (the locked rows, the workspace's Always deny list, the level's rules) and grouped by
//! what they do; a row that never answers (a row above covers it) or that only says what
//! Everything else says is left out, and past [`ROWS_MAX`] the rest are counted.
//!
//! Only this section changes when the conversation's level does: an outside agent's session
//! is then told this section alone (Claude Code's kept note).
//!
//! **Judged nowhere here:** the text says what [`ApprovalLevel::decide_item`] and the engine's
//! gates do; changing it changes nothing they decide.

use crate::conditions::{Setup, render_with};
use crate::instructions::one_line_within;
use crate::permission_items::{
    ApprovalLevel, Item, Kind, RiskSizes, Rule, Size, SizeCondition, State, hides, locked_rules,
};
use crate::prompt_sources::PERMISSIONS_FILE;

/// The line of [`PERMISSIONS_FILE`] that becomes the level's sentence.
pub const LEVEL_LINE: &str = "{level}";

/// Most characters of the level's name, the person's text, kept on one line.
pub const NAME_MAX: usize = 80;

/// Most characters of one item named, kept on one line.
pub const ITEM_MAX: usize = 80;

/// Most rows said; the others are counted and left to `papote.list_permissions`.
pub const ROWS_MAX: usize = 12;

/// The section for a conversation whose acts are judged by `level`, with its workspace's
/// `always_deny` list, sizes by `sizes`, in `setup`. A called agent's is its caller's level, the
/// one its acts are judged by.
pub fn render(
    level: &ApprovalLevel,
    always_deny: &[Item],
    sizes: &RiskSizes,
    setup: &Setup,
) -> String {
    let (never_asks, autonomous) = (level.never_asks(), level.asks_nothing(sizes));
    let terms = |term: &str| match term {
        "level:never-asks" => Some(never_asks),
        "level:autonomous" => Some(autonomous),
        _ => None,
    };
    let text = render_with(PERMISSIONS_FILE, setup, &terms);
    let said = level_sentence(level, always_deny, sizes, setup);
    let lines: Vec<&str> = text
        .lines()
        .map(|line| {
            if line.trim() == LEVEL_LINE {
                said.as_str()
            } else {
                line
            }
        })
        .collect();
    lines.join("\n").trim().to_owned()
}

/// What the level does, in a few sentences.
fn level_sentence(
    level: &ApprovalLevel,
    always_deny: &[Item],
    sizes: &RiskSizes,
    setup: &Setup,
) -> String {
    let name = one_line_within(&level.name, NAME_MAX);
    let rows = rows_in_order(level, always_deny);
    let said = said_rows(&rows, level, sizes);
    let more = said.len().saturating_sub(ROWS_MAX);
    let shown = &said[..said.len().min(ROWS_MAX)];
    let of = |state: State| -> Vec<String> {
        shown
            .iter()
            .filter(|r| r.state == state)
            .map(|r| phrase(r))
            .collect()
    };
    let mut asks = of(State::Ask);
    // The engine's gate: a large tool that only Everything else allows still asks, on a level
    // that asks at all.
    if large_tool_asks(&rows, level) {
        asks.push("a large tool call no row allows".to_owned());
    }
    let (denies, allows) = (of(State::Deny), of(State::Allow));
    let mut out = vec![format!("Your approval level is \"{name}\".")];
    let listed = |head: &str, items: &[String]| format!("{head}: {}.", items.join(", "));
    if !asks.is_empty() {
        out.push(listed("Asks on a card first (the turn waits)", &asks));
    }
    if !denies.is_empty() {
        out.push(listed("Refused at once", &denies));
    }
    if !allows.is_empty() {
        out.push(listed("Runs with no card", &allows));
    }
    if more > 0 {
        let tool = if setup.offers(crate::permission_tools::LIST_PERMISSIONS) {
            ": papote__list_permissions lists them all"
        } else {
            ""
        };
        out.push(format!("{more} more rows are not listed here{tool}."));
    }
    let nothing_else = asks.is_empty() && denies.is_empty() && allows.is_empty() && more == 0;
    let lead = if nothing_else {
        "Every act"
    } else {
        "Everything else"
    };
    out.push(match level.everything_else {
        State::Allow => format!("{lead} runs with no card."),
        State::Ask => format!("{lead} asks on a card first (the turn waits)."),
        State::Deny => format!("{lead} is refused."),
    });
    out.join(" ")
}

/// The rows the level answers from, in order: the locked rows (none on a level that never
/// asks), the Always deny items (Deny, any size), then its rules; with how many are locked.
fn rows_in_order(level: &ApprovalLevel, always_deny: &[Item]) -> (Vec<Rule>, usize) {
    let locked = if level.never_asks() {
        Vec::new()
    } else {
        locked_rules()
    };
    let n_locked = locked.len();
    let denied = always_deny.iter().map(|item| Rule {
        item: item.clone(),
        size: SizeCondition::Any,
        state: State::Deny,
        once_a_turn: false,
    });
    let rows = locked
        .into_iter()
        .chain(denied)
        .chain(level.rules.iter().cloned())
        .collect();
    (rows, n_locked)
}

/// The rows worth saying, in order: none a row above covers (it never answers); no locked row
/// that a later row of the same answer covers with nothing between them of another answer
/// about that kind (the later row says it); none that answers as Everything else does with no
/// later row of another answer about its kind.
fn said_rows<'a>(
    (rows, n_locked): &'a (Vec<Rule>, usize),
    level: &ApprovalLevel,
    sizes: &RiskSizes,
) -> Vec<&'a Rule> {
    let other_later = |i: usize, until: usize| {
        let rule = &rows[i];
        rows[i + 1..until]
            .iter()
            .any(|l| l.state != rule.state && l.item.kind() == rule.item.kind())
    };
    rows.iter()
        .enumerate()
        .filter(|&(i, rule)| {
            let hidden_above = rows[..i].iter().any(|upper| hides(upper, rule, sizes));
            let said_later = i < *n_locked
                && (i + 1..rows.len()).any(|j| {
                    rows[j].state == rule.state
                        && hides(&rows[j], rule, sizes)
                        && !other_later(i, j)
                });
            let as_else = rule.state == level.everything_else && !other_later(i, rows.len());
            !hidden_above && !said_later && !as_else
        })
        .map(|(_, rule)| rule)
        .collect()
}

/// Whether a large tool's call that only Everything else allows asks all the same
/// (`Engine::large_needs_card`): on a level that asks at all, whose Everything else allows,
/// when no row answers every large tool first.
fn large_tool_asks((rows, _): &(Vec<Rule>, usize), level: &ApprovalLevel) -> bool {
    let Ok(any_tool) = Item::parse("tool:*") else {
        return false;
    };
    level.everything_else == State::Allow
        && !level.never_asks()
        && !rows
            .iter()
            .any(|r| r.item.covers(&any_tool) && r.size.admits(Size::Large))
}

/// One row in words: a whole kind (`program:*`) by what it is, any other item as written.
fn phrase(rule: &Rule) -> String {
    let size = match rule.size {
        SizeCondition::Any => "",
        SizeCondition::MediumOrLarge => "medium or large ",
        SizeCondition::Large => "large ",
    };
    let whole_kind = rule.item.target() == "*";
    let template = kind_words(rule.item.kind()).filter(|_| whole_kind);
    let mut text = match template {
        Some(words) if words.contains("{s}") => words.replace("{s}", size),
        Some(words) => with_size(words.to_owned(), size),
        None => with_size(
            format!("`{}`", one_line_within(&rule.item.to_string(), ITEM_MAX)),
            size,
        ),
    };
    if rule.once_a_turn && rule.state == State::Ask {
        text.push_str(" (once a turn)");
    }
    text
}

/// `text`, then its size in brackets when it has one.
fn with_size(text: String, size: &str) -> String {
    match size.trim() {
        "" => text,
        size => format!("{text} ({size})"),
    }
}

/// What a whole kind's acts are, `{s}` where a size goes.
fn kind_words(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Program => "a {s}program",
        Kind::Tool => "a {s}tool call",
        Kind::ToolAdd => "adding a {s}tool",
        Kind::AgentCall => "calling another agent",
        Kind::SettingsChange => "changing a setting",
        Kind::PluginAdd => "adding a plugin",
        Kind::PluginGrant => "giving a plugin a {s}permission",
        Kind::WorkspaceDelete => "deleting a workspace",
        Kind::Network => "a host a command reaches",
        Kind::Page => "opening a page",
        Kind::ConversationChild => "acting on a conversation you started",
        _ => return None,
    })
}

#[cfg(test)]
#[path = "permission_text_tests.rs"]
mod tests;
