//! `papote.confirm`: the agent asks for a go-ahead before an action outside the workspace, hard
//! to undo or granting reach. Its `confirmation` card waits, like `papote.ask`; the answer is
//! the call's result. A decline is a normal result, not an error (wiki: Core tools and cards ›
//! `papote.confirm`); only the gate's decline is an error. The gate holds the core's
//! command tool, by the conversation's approval mode, and every call of a plugin tool its
//! manifest marks in `confirm` (`engine/gate.rs`).

use crate::permission_items::Size;
use crate::plugin::working_folder_end::EndPlan;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use ts_rs::TS;

/// Dotted name of the tool.
pub const CONFIRM: &str = "papote.confirm";

/// The tool's description for the model.
pub const CONFIRM_DESCRIPTION: &str = "Ask the person for a go-ahead before an action outside \
the workspace, hard to undo, or granting reach. The turn waits; the result is `Confirmed.` or \
`Declined by the person: <reason>.`. If declined, do not do the action.";

/// Most characters of `action`.
pub const ACTION_MAX: usize = 120;

/// Most characters of a card's `details`: a `papote.call_agent` card quotes a task of up to
/// 20,000 characters whole; past it a card is cut (`card_text::shown`), and `papote.confirm`
/// refuses longer ones.
pub const DETAILS_MAX: usize = 24_000;

/// Most characters of the person's reason for a decline.
pub const REASON_MAX: usize = 1_000;

/// Why the go-ahead is asked: the three cases of the wiki's Agent–user interaction › Approval,
/// and a plugin gate's fourth, `changes-workspace` (Plugin manifest › Marking tools).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ConfirmWhy {
    /// The action reaches outside the workspace.
    OutsideWorkspace,
    /// The action is hard to undo.
    HardToUndo,
    /// The action grants reach (access, permissions).
    GrantsReach,
    /// The action changes something inside the workspace and can be undone: the fourth case,
    /// a plugin tool's manifest mark only (`changes-workspace`); `papote.confirm` refuses it,
    /// since the agent asks only for the three cases of Approval.
    ChangesWorkspace,
    /// The first call of a plugin tool in the workspace that the person has not allowed yet
    /// (the gate's only, like `changes-workspace`): a plugin does not choose which of its tools
    /// ask, the person does, once per tool (wiki: Plugin abuse review, finding 3).
    FirstUse,
}

/// Who raised a `confirmation` card: the agent's `papote.confirm`, the core's gate, or a
/// plugin's own `confirm.ask` during one of its tool calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ConfirmSource {
    /// `papote.confirm`.
    Agent,
    /// The core's gate: before a tool call or a command the conversation's approval level
    /// asks for, a plugin's tool as well as a core one ([`ConfirmWhy`] says why).
    Gate,
    /// A plugin's `confirm.ask` while it serves a conversation's tool call
    /// ([`crate::plugin::confirm_ask`]): always shown to the person, whatever the approval
    /// level; no rule and no agent answers it. The card names the plugin (`plugin`).
    Plugin,
}

/// The plugin that raised a `confirmation` card of `source: "plugin"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConfirmPlugin {
    /// Its id, as in the workspace's plugin list.
    pub id: String,
    /// Its name, from its manifest.
    pub name: String,
}

/// `confirmation` data, fixed once shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConfirmationData {
    /// `agent` for `papote.confirm`.
    pub source: ConfirmSource,
    /// What will be done, one line.
    pub action: String,
    /// Markdown: paths, targets, amounts.
    pub details: String,
    /// Which case it is.
    pub why: ConfirmWhy,
    /// From the gate: the held tool, dotted. Absent for `papote.confirm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tool: Option<String>,
    /// From the Browser plugin's origin gate (piece 4): the host an agent's page asks to open,
    /// neither local, allowed nor private. The card then offers **Allow once** (`confirm`),
    /// **Always allow** this host (`always-allow`, added to the plugin's `allowedHosts` in the
    /// workspace) and **Decline**. Absent on every other card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub host: Option<String>,
    /// From the gate, before the first call of a plugin tool the person has not allowed in the
    /// workspace: the card offers **Allow once** (`confirm`), **Always allow** this tool
    /// (`always-allow`, recorded in the plugin's grant, so it no longer asks there) and
    /// **Decline**. Absent (false) on every other card.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub first_use: bool,
    /// From a plugin's `confirm.ask` (`source: "plugin"`): the plugin asking. Absent on every
    /// other card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<ConfirmPlugin>,
    /// From a plugin's `confirm.ask`: what the action acts on, one line (a repository, an
    /// environment, a pull request). On the gate's card of `papote.run_trimmed`: the item its
    /// **Always allow** and **Never** write (`program:cargo`). Absent on other cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target: Option<String>,
    /// From a plugin's `confirm.ask`: up to five warnings, one line each, shown above the
    /// details. Absent (empty) on every other card.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub warnings: Vec<String>,
    /// From a plugin's `confirm.ask`: the text the person must type exactly before
    /// **Confirm** is taken (`card.answer`'s `typed`; the server checks it). Absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub type_to_confirm: Option<String>,
    /// From a plugin's `confirm.ask`: 2 to 4 choices, drawn as one button each (the first as
    /// primary) in place of **Confirm**, with **Decline** shown as **Cancel**. A **Confirm**
    /// of such a card names one (`card.answer`'s `pick`). The gate's card of
    /// `papote.run_trimmed` has three: `allow-once` (runs the call), `always-allow` (an allow
    /// row at the top of the conversation's level in its workspace, then runs it) and `never`
    /// (the item joins the workspace's Always deny list; the call is refused). Absent (empty)
    /// on every other card.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<PluginChoice>>")]
    pub choices: Vec<PluginChoice>,
    /// From a plugin's `confirm.ask` with `choices`: what the end dialog of a choice naming an
    /// end action shows, by choice id, checked and cut as the filler's `endPlan` answer is. The
    /// plugin is blocked in its tool while the card waits and cannot answer `endPlan`, so
    /// `conversation.endPlan` with this `card` reads it from here. Absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plans: Option<BTreeMap<String, EndPlan>>,
    /// The card asks to grant an account (`account:<provider>[/<key>]`, design: Connected
    /// accounts › 5.3): most of its words are Papote's (the scopes come from the catalogue),
    /// only the quoted reason is the asker's. Absent (false) on every other card.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub account_card: bool,
    /// From `papote.request_permission`'s gate card and a plugin's own account request: the
    /// item asked, for whom, in words, with its size and the asker's reason, so the card can
    /// draw them on its face rather than only in `details`. Absent on every other card, and on
    /// such cards saved before it existed.
    // Boxed, so every other card stays small (clippy's `large_enum_variant` on `CardBody`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub grant: Option<Box<ConfirmGrant>>,
}

/// What a permission card asks to add (`ConfirmationData::grant`): the grantee is always the
/// plugin, never the agent that asked for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConfirmGrant {
    /// The id of the plugin that gets the item.
    pub plugin: String,
    /// Its name, from its manifest, when the plugin is found. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin_name: Option<String>,
    /// The item as written (`program:powershell`, `account:google/me@gmail.com`).
    pub item: String,
    /// The item in Papote's words (for an account, with its scopes' words).
    pub says: String,
    /// Its size, as the conversation's risk sizes rate it.
    pub size: Size,
    /// Why, in the asker's own words, as the request holds them.
    pub reason: String,
}

/// One choice of a plugin's `confirm.ask` (`choices`): a button of its card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PluginChoice {
    /// `[a-z][a-z0-9-]{0,31}`, unique on the card: what the answer's `choice` and the
    /// outcome's `pick` say. May name an end action of the plugin's working folder, which the
    /// shell then opens as the end dialog instead of answering.
    pub id: String,
    /// The button's text, one line of 1 to 40 visible characters.
    pub title: String,
    /// A Lucide icon name, as a manifest's icons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
    /// Drawn in the danger tone (a discard). Absent (false) otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub danger: bool,
}

impl ConfirmationData {
    /// A card of `source` with the fields every source sets, none of a plugin's own.
    pub fn of(source: ConfirmSource, action: String, details: String, why: ConfirmWhy) -> Self {
        Self {
            source,
            action,
            details,
            why,
            tool: None,
            host: None,
            first_use: false,
            plugin: None,
            target: None,
            warnings: Vec::new(),
            type_to_confirm: None,
            choices: Vec::new(),
            plans: None,
            account_card: false,
            grant: None,
        }
    }
}

/// The person's button on a `confirmation` card (`card.answer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ConfirmChoice {
    /// **Confirm**; **Allow once** on a card naming a `host`.
    Confirm,
    /// **Always allow** the card's `host`: only on a card naming one.
    AlwaysAllow,
    /// **Decline**, with an optional reason.
    Decline,
}

/// What the person decided, as saved in the outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ConfirmDecision {
    /// Go ahead (**Allow once** on a card naming a `host`).
    Confirmed,
    /// Go ahead, and the card's `host` is allowed from now on.
    AlwaysAllowed,
    /// Do not.
    Declined,
}

/// `confirmation` outcome. Unknown fields are refused, so an `add-plugin` outcome (which has
/// `alsoAdded`) is never read as this one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConfirmationOutcome {
    /// What the person decided.
    pub decision: ConfirmDecision,
    /// The person's reason for a decline; `null` when none, and always on a confirm.
    pub reason: Option<String>,
    /// On a card with `choices`, confirmed: the `id` of the choice picked. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pick: Option<String>,
}

impl ConfirmationOutcome {
    /// `decision` with `reason`, no pick.
    pub fn of(decision: ConfirmDecision, reason: Option<String>) -> Self {
        Self {
            decision,
            reason,
            pick: None,
        }
    }
}

/// The `inputSchema` of `papote.confirm`.
pub fn confirm_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["action", "details", "why"],
        "properties": {
            "action": { "type": "string", "minLength": 1, "maxLength": ACTION_MAX,
                "description": "What you will do, one line." },
            "details": { "type": "string", "minLength": 1, "maxLength": DETAILS_MAX,
                "description": "Markdown: the paths, targets, amounts." },
            "why": { "type": "string",
                "enum": ["outside-workspace", "hard-to-undo", "grants-reach"] }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    action: String,
    details: String,
    why: ConfirmWhy,
}

/// Reads and checks a `papote.confirm` call. The error text goes to the model.
pub fn parse_confirm(input: &Value) -> Result<ConfirmationData, String> {
    let Input {
        action,
        details,
        why,
    } = serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let action = action.trim().to_owned();
    if action.is_empty()
        || action.chars().count() > ACTION_MAX
        || !crate::card_text::is_one_line(&action)
    {
        return Err(format!(
            "invalid params: action must be one line of 1 to {ACTION_MAX} visible characters"
        ));
    }
    if details.trim().is_empty() {
        return Err("invalid params: details is empty".into());
    }
    if details.chars().count() > DETAILS_MAX {
        return Err(format!(
            "invalid params: details is over {DETAILS_MAX} characters"
        ));
    }
    if matches!(why, ConfirmWhy::ChangesWorkspace | ConfirmWhy::FirstUse) {
        return Err(
            "invalid params: why must be outside-workspace, hard-to-undo or grants-reach".into(),
        );
    }
    Ok(ConfirmationData::of(
        ConfirmSource::Agent,
        action,
        details,
        why,
    ))
}

/// The card's plain text: `Confirmation: <action> (<why>)`.
pub fn fallback(data: &ConfirmationData) -> String {
    let why = match data.why {
        ConfirmWhy::OutsideWorkspace => "outside-workspace",
        ConfirmWhy::HardToUndo => "hard-to-undo",
        ConfirmWhy::GrantsReach => "grants-reach",
        ConfirmWhy::ChangesWorkspace => "changes-workspace",
        ConfirmWhy::FirstUse => "first-use",
    };
    format!("Confirmation: {} ({why})", data.action)
}

/// The outcome of the person's button. `reason` is kept for a decline only, trimmed, empty as
/// none; over [`REASON_MAX`] characters is an error for the shell.
pub fn outcome_of(
    choice: ConfirmChoice,
    reason: Option<&str>,
) -> Result<ConfirmationOutcome, String> {
    Ok(match choice {
        ConfirmChoice::Confirm => ConfirmationOutcome::of(ConfirmDecision::Confirmed, None),
        ConfirmChoice::AlwaysAllow => ConfirmationOutcome::of(ConfirmDecision::AlwaysAllowed, None),
        ConfirmChoice::Decline => {
            let reason = reason.map(str::trim).filter(|r| !r.is_empty());
            if reason.is_some_and(|r| r.chars().count() > REASON_MAX) {
                return Err(format!("the reason is over {REASON_MAX} characters"));
            }
            ConfirmationOutcome::of(ConfirmDecision::Declined, reason.map(str::to_owned))
        }
    })
}

/// The tool result: `Confirmed.` or `Declined by the person: <reason>.`; never an error.
pub fn result_text(outcome: &ConfirmationOutcome) -> String {
    match outcome.decision {
        ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => "Confirmed.".into(),
        ConfirmDecision::Declined => {
            let reason = outcome.reason.as_deref().unwrap_or("no reason given");
            let reason = reason.trim_end_matches('.');
            format!("Declined by the person: {reason}.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(action: &str) -> Value {
        json!({ "action": action, "details": "`git push --force` to origin/main", "why": "hard-to-undo" })
    }

    #[test]
    fn a_call_is_checked() {
        let data = parse_confirm(&input("  Force-push main ")).unwrap();
        assert_eq!(data.action, "Force-push main");
        assert_eq!(data.source, ConfirmSource::Agent);
        assert_eq!(
            fallback(&data),
            "Confirmation: Force-push main (hard-to-undo)"
        );
        assert!(parse_confirm(&input("")).is_err());
        assert!(parse_confirm(&input(&"x".repeat(121))).is_err());
        assert!(parse_confirm(&input("two\nlines")).is_err());
        assert!(parse_confirm(&input("a\rb")).is_err());
        assert!(parse_confirm(&input("rm \u{202E}gnp.exe")).is_err());
        let mut long = input("ok");
        long["details"] = json!("x".repeat(DETAILS_MAX + 1));
        assert!(parse_confirm(&long).is_err());
        let mut extra = input("ok");
        extra["more"] = json!(1);
        assert!(parse_confirm(&extra).is_err());
        let bad_why = json!({ "action": "a", "details": "d", "why": "because" });
        assert!(parse_confirm(&bad_why).is_err());
        // The fourth reason is a plugin gate's, never the agent's.
        let gate_only = json!({ "action": "a", "details": "d", "why": "changes-workspace" });
        assert!(parse_confirm(&gate_only).is_err());
        let first_use = json!({ "action": "a", "details": "d", "why": "first-use" });
        assert!(parse_confirm(&first_use).is_err());
    }

    #[test]
    fn a_gate_card_may_say_changes_workspace() {
        let data = ConfirmationData {
            tool: Some("dashboard.write_note".into()),
            ..ConfirmationData::of(
                ConfirmSource::Gate,
                "Dashboard: write the note of panel p_1".into(),
                "d".into(),
                ConfirmWhy::ChangesWorkspace,
            )
        };
        assert_eq!(
            serde_json::to_value(&data).unwrap()["why"],
            "changes-workspace"
        );
        assert_eq!(
            fallback(&data),
            "Confirmation: Dashboard: write the note of panel p_1 (changes-workspace)"
        );
    }

    #[test]
    fn a_card_saved_before_the_grant_field_still_reads() {
        let old = json!({ "source": "gate", "action": "Add a permission to docker",
            "details": "d", "why": "grants-reach", "tool": "papote.request_permission" });
        let data: ConfirmationData = serde_json::from_value(old).unwrap();
        assert_eq!(data.grant, None);
        assert!(serde_json::to_value(&data).unwrap().get("grant").is_none());
    }

    #[test]
    fn the_result_says_what_the_person_chose() {
        let yes = outcome_of(ConfirmChoice::Confirm, Some("ignored")).unwrap();
        assert_eq!(yes.reason, None);
        assert_eq!(result_text(&yes), "Confirmed.");
        let no = outcome_of(ConfirmChoice::Decline, Some(" Not today. ")).unwrap();
        assert_eq!(result_text(&no), "Declined by the person: Not today.");
        let bare = outcome_of(ConfirmChoice::Decline, Some("  ")).unwrap();
        assert_eq!(
            result_text(&bare),
            "Declined by the person: no reason given."
        );
        assert!(outcome_of(ConfirmChoice::Decline, Some(&"x".repeat(1001))).is_err());
    }
}
