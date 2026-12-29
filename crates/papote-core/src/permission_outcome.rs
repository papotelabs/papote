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
/// `owner`'s lists answer first (granted already, or blocked by the person), then `level`, with
/// its workspace's `always_deny` list, judges the act `plugin.grant:<owner>:<item>` at the size
/// `sizes` gives the item, as step ③ of an access does. `owner` is a plugin id or `papote`.
///
/// # Errors
/// [`ItemError`] when `owner` is not an id or `item` is itself a `plugin.grant`: no such request
/// can be made.
pub fn outcome(
    owner: &str,
    item: &Item,
    granted: &[Item],
    blocked: &[Item],
    (level, always_deny): (&ApprovalLevel, &[Item]),
    sizes: &RiskSizes,
) -> Result<Outcome, ItemError> {
    outcome_declared(
        owner,
        item,
        true,
        granted,
        blocked,
        (level, always_deny),
        sizes,
    )
}

/// [`outcome`] for a request that may name something the plugin's manifest never declared
/// (`declared` false: a `network` or `secret` item it does not list), which is sized large
/// ([`RiskSizes::size_of_grant_request`]). Any program is large either way.
///
/// # Errors
/// As [`outcome`].
pub fn outcome_declared(
    owner: &str,
    item: &Item,
    declared: bool,
    granted: &[Item],
    blocked: &[Item],
    (level, always_deny): (&ApprovalLevel, &[Item]),
    sizes: &RiskSizes,
) -> Result<Outcome, ItemError> {
    outcome_at(
        owner,
        item,
        standing(item, granted, blocked),
        sizes.size_of_grant_request(item, declared),
        (level, always_deny),
    )
}

/// [`outcome`] once the item's `standing` and `size` are known: what an account request comes
/// to, whose standing and size depend on its scopes
/// ([`crate::permission_items::account::standing_with_scopes`],
/// [`RiskSizes::size_of_account`]).
///
/// # Errors
/// As [`outcome`].
pub fn outcome_at(
    owner: &str,
    item: &Item,
    standing: Standing,
    size: Size,
    (level, always_deny): (&ApprovalLevel, &[Item]),
) -> Result<Outcome, ItemError> {
    match standing {
        Standing::Granted => return Ok(Outcome::Granted),
        Standing::Blocked => return Ok(Outcome::Blocked),
        Standing::Open => {}
    }
    let wrapped = Item::grant(owner, item)?;
    Ok(match level.decide_item(&wrapped, always_deny, size).state {
        State::Allow => Outcome::AtOnce,
        State::Ask => Outcome::Card,
        State::Deny => Outcome::Refused,
    })
}

/// Where the person changes what answers for `owner`: a plugin's page, or for Papote's own tools
/// (which have no lists of their own) the workspace's approval levels and Always deny list.
pub fn settings_place(owner: &str) -> &'static str {
    if owner == CORE_ID {
        "Settings › Agents & models › Approval levels"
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

/// What `papote.request_tool` would come to for a tool that exists in the workspace and is not
/// offered to the conversation (wiki: Core tools and cards › A missing tool is named). The
/// request decides with [`tool_outcome`] and a call of the missing tool words its error from
/// the same value ([`ToolOutcome::missing_text`]), so the two cannot drift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolOutcome {
    /// The person removed it from this conversation, at this time (RFC 3339).
    Removed(String),
    /// A called or handed-over agent asks for a tool its caller does not have.
    OutsideCaller,
    /// The level denies adding it, or calling it.
    Refused,
    /// The agent has no `papote.request_tool`: only the person can add it.
    PersonOnly,
    /// The level allows adding it: added at once, with no card.
    AtOnce,
    /// The level asks: the person gets a card.
    Card,
}

/// What asking for a missing tool comes to, in the order of the checks: the person's removal,
/// the caller's bound, the level (a Deny of `add` or of `call` refuses), whether the agent can
/// ask at all, then what the level does with `tool.add`.
pub fn tool_outcome(
    removed_at: Option<String>,
    within_caller: bool,
    add: State,
    call: State,
    can_request: bool,
) -> ToolOutcome {
    if let Some(at) = removed_at {
        return ToolOutcome::Removed(at);
    }
    if !within_caller {
        return ToolOutcome::OutsideCaller;
    }
    if add == State::Deny || call == State::Deny {
        return ToolOutcome::Refused;
    }
    if !can_request {
        return ToolOutcome::PersonOnly;
    }
    match add {
        State::Allow => ToolOutcome::AtOnce,
        _ => ToolOutcome::Card,
    }
}

impl ToolOutcome {
    /// The error a call of `tool`, which exists here but is not offered, answers.
    pub fn missing_text(&self, tool: &str) -> String {
        let request = wire_name(crate::request_tool::REQUEST_TOOL);
        let lead = format!("{tool} exists but is not available to this conversation.");
        match self {
            ToolOutcome::Removed(at) => format!(
                "{tool} was removed from this conversation by the person at {at}. Only they can \
                 add it again."
            ),
            ToolOutcome::OutsideCaller => {
                format!("{lead} The agent that called you does not have it either.")
            }
            ToolOutcome::Refused => format!(
                "{lead} Your approval level refuses to add it; only the person can, in this \
                 conversation's tools."
            ),
            ToolOutcome::PersonOnly => {
                format!("{lead} Only the person can add it, in this conversation's tools.")
            }
            ToolOutcome::AtOnce => {
                format!("{lead} {request} adds it at once at your approval level.")
            }
            ToolOutcome::Card => format!("{lead} {request} asks the person on a card."),
        }
    }

    /// The error `papote.request_tool` answers for `tool`, or `None` when the request goes on
    /// ([`ToolOutcome::AtOnce`], [`ToolOutcome::Card`]).
    pub fn refusal(&self, tool: &str) -> Option<String> {
        match self {
            ToolOutcome::Removed(at) => Some(format!(
                "removed by the person at {at}. Only they can add it again, in this \
                 conversation's tools."
            )),
            ToolOutcome::OutsideCaller => Some(format!(
                "{tool} is not available to the agent that called you: a called agent never gets \
                 more than its caller. Ask the person, or tell your caller."
            )),
            ToolOutcome::Refused => Some(format!(
                "refused by the agent's approval level: it may not add {tool}. Only the person can \
                 change the level."
            )),
            ToolOutcome::PersonOnly | ToolOutcome::AtOnce | ToolOutcome::Card => None,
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
    /// For an account: the scopes the manifest declares, which the request names. Empty
    /// otherwise.
    pub scopes: Vec<String>,
}

/// The items of `requested` (what a manifest asks for) that `owner`'s lists do not grant, in
/// order, each with what asking for it would come to. An item Granted holds as written, or
/// covers, is left out; one the person blocked is kept, so the result can say so.
pub fn gaps(
    owner: &str,
    requested: &[Item],
    granted: &[Item],
    blocked: &[Item],
    judged: (&ApprovalLevel, &[Item]),
    sizes: &RiskSizes,
) -> Vec<Gap> {
    requested
        .iter()
        .filter(|item| !granted.contains(item))
        .filter_map(
            |item| match outcome(owner, item, granted, blocked, judged, sizes) {
                Ok(Outcome::Granted) | Err(_) => None,
                Ok(outcome) => Some(Gap {
                    item: item.clone(),
                    size: sizes.size_of_grant_request(item, true),
                    outcome,
                    scopes: Vec::new(),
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
        let scopes = if gap.scopes.is_empty() {
            String::new()
        } else {
            format!(" with the scopes {}", gap.scopes.join(", "))
        };
        text.push_str(&format!(
            "\n- {}{scopes} ({}): {}.",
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
