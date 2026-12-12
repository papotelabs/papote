//! What `papote.request_permission` would come to for an item, and the words a tool result uses
//! to say so (wiki: Permissions and approval levels › 5 and 7).
//!
//! One function, [`outcome`], reads an owner's lists and the conversation's approval level. The
//! request tool decides with it, and every result that reports a missing grant (a source read
//! again, a plugin restarted or proposed though added, a tool refused something) words its next
//! step from it ([`Outcome::next_step`], [`gaps_text`], [`refusal_result`]). So what a result
//! promises is what the request then does: the two cannot drift.

use crate::permission_items::{ApprovalLevel, Item, ItemError, RiskSizes, Size, State};
use crate::permission_tools::{REQUEST_PERMISSION, Standing, standing};
use crate::plugin::names::CORE_ID;
use crate::plugin::refused::Refusal;
use crate::restart_plugin::RESTART_PLUGIN;
use crate::tools::wire_name;

/// Most items a result lists one by one; the rest are counted.
pub const MAX_GAPS: usize = 12;

/// What a request to add an item to an owner's Granted list would come to, as things stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Granted already: there is nothing to ask.
    Granted,
    /// The person blocked it: refused with no card, and only they unblock it.
    Blocked,
    /// The level allows it: added at once, with no card.
    AtOnce,
    /// The level asks: the person gets a card, and the turn waits for their answer.
    Card,
    /// The level denies it: refused with no card.
    Refused,
}

/// What asking to add `item` (a value or a glob) to `owner`'s Granted list would come to:
/// `owner`'s lists answer first (granted already, or blocked by the person), then `level` judges
/// the act `plugin.grant:<owner>:<item>` at the size `sizes` gives the item, as step ③ of an
/// access does. `owner` is a plugin id or `papote`.
///
/// # Errors
/// [`ItemError`] when `owner` is not an id or `item` is itself a `plugin.grant`: no such request
/// can be made.
pub fn outcome(
    owner: &str,
    item: &Item,
    granted: &[Item],
    blocked: &[Item],
    level: &ApprovalLevel,
    sizes: &RiskSizes,
) -> Result<Outcome, ItemError> {
    match standing(item, granted, blocked) {
        Standing::Granted => return Ok(Outcome::Granted),
        Standing::Blocked => return Ok(Outcome::Blocked),
        Standing::Open => {}
    }
    let wrapped = Item::grant(owner, item)?;
    Ok(
        match level.decide_item(&wrapped, sizes.size_of(item)).state {
            State::Allow => Outcome::AtOnce,
            State::Ask => Outcome::Card,
            State::Deny => Outcome::Refused,
        },
    )
}

/// Where the person changes `owner`'s lists themselves: a plugin's page, or the workspace's
/// settings for Papote's own permissions.
pub fn settings_place(owner: &str) -> &'static str {
    if owner == CORE_ID {
        "Settings › This workspace › Permissions"
    } else {
        "the plugin's settings"
    }
}

impl Outcome {
    /// The next step for an item of `owner` with this outcome, as the end of a sentence about
    /// the item: the tool that adds it and what the level does with the call, or that only the
    /// person can act and where.
    pub fn next_step(self, owner: &str) -> String {
        let tool = wire_name(REQUEST_PERMISSION);
        let settings = settings_place(owner);
        match self {
            Outcome::Granted => "granted already".to_owned(),
            Outcome::AtOnce => format!("{tool} adds it at once at your approval level"),
            Outcome::Card => format!("{tool} asks the person on a card"),
            Outcome::Refused => {
                format!("your approval level refuses to add it; only the person can, in {settings}")
            }
            Outcome::Blocked => {
                format!("blocked by the person; only they can unblock it, in {settings}")
            }
        }
    }
}

/// An item a plugin's manifest requests that its grant in the workspace does not cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    /// The item, as the manifest requests it.
    pub item: Item,
    /// Its size, by the person's Risk sizes table.
    pub size: Size,
    /// What asking for it would come to: never [`Outcome::Granted`].
    pub outcome: Outcome,
}

/// The items of `requested` (what a manifest asks for) that `owner`'s lists do not grant, in
/// order, each with what asking for it would come to. An item Granted holds as written, or
/// covers, is left out; one the person blocked is kept, so the result can say so.
pub fn gaps(
    owner: &str,
    requested: &[Item],
    granted: &[Item],
    blocked: &[Item],
    level: &ApprovalLevel,
    sizes: &RiskSizes,
) -> Vec<Gap> {
    requested
        .iter()
        .filter(|item| !granted.contains(item))
        .filter_map(
            |item| match outcome(owner, item, granted, blocked, level, sizes) {
                Ok(Outcome::Granted) | Err(_) => None,
                Ok(outcome) => Some(Gap {
                    item: item.clone(),
                    size: sizes.size_of(item),
                    outcome,
                }),
            },
        )
        .collect()
}

/// What a result says of `gaps`, the items `plugin` asks for beyond its grant in the
/// conversation's workspace: a line per item with its size and its next step, at most
/// [`MAX_GAPS`] of them, then where a file item applies. `None` when there is none.
pub fn gaps_text(plugin: &str, gaps: &[Gap]) -> Option<String> {
    if gaps.is_empty() {
        return None;
    }
    let mut text = format!(
        "{plugin} asks for more than it is granted in this workspace, and runs without it \
         until then:"
    );
    for gap in gaps.iter().take(MAX_GAPS) {
        text.push_str(&format!(
            "\n- {} ({}): {}.",
            gap.item,
            gap.size,
            gap.outcome.next_step(plugin)
        ));
    }
    let more = gaps.len().saturating_sub(MAX_GAPS);
    if more > 0 {
        text.push_str(&format!(
            "\n…and {more} more, not listed: compare its manifest with {}.",
            wire_name(crate::permission_tools::LIST_PERMISSIONS)
        ));
    }
    let addable = |g: &Gap| matches!(g.outcome, Outcome::AtOnce | Outcome::Card);
    if gaps.iter().any(|g| g.item.kind().is_files() && addable(g)) {
        text.push_str(&format!(
            "\nA file item applies once the plugin restarts: {}.",
            wire_name(RESTART_PLUGIN)
        ));
    }
    Some(text)
}

/// The line a tool's result has for `refusal`, an access refused after the call for want of
/// `item`, when asking for the item would come to `outcome`. The person was shown a card
/// either way. A level that adds the item at once lets the agent go on without waiting for
/// that card, and the line names the call; a level that refuses says the card is the only way.
/// Otherwise the line is [`Refusal::tool_result`]: the card already out is the level's answer.
pub fn refusal_result(refusal: &Refusal, item: &Item, outcome: Outcome) -> String {
    let refused = format!(
        "refused by the sandbox: {} {}.",
        refusal.resource.as_str(),
        refusal.target
    );
    match outcome {
        Outcome::AtOnce => format!(
            "{refused} The person has been asked on a card, and you need not wait for it: {} \
             {{ \"plugin\": \"{}\", \"item\": \"{item}\" }} adds it at once at your approval \
             level; then retry.",
            wire_name(REQUEST_PERMISSION),
            refusal.plugin
        ),
        Outcome::Refused => format!(
            "{refused} The person has been asked on a card; your approval level refuses to add \
             it yourself, so retry only if you are told it is allowed."
        ),
        Outcome::Granted | Outcome::Blocked | Outcome::Card => refusal.tool_result(),
    }
}

#[cfg(test)]
#[path = "permission_outcome_tests.rs"]
mod tests;
