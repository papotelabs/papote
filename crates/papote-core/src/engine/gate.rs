//! The core's confirmation gate (wiki: Core tools and cards › The confirmation gate): a call
//! held on a `confirmation` card with `source: "gate"` until the person answers, whatever the
//! agent does. Two kinds of call are held: `papote.run_trimmed`, as the conversation's approval
//! mode asks ([`super::command`]), and a plugin tool: on every call when its manifest marks it
//! in `confirm` (Plugin manifest › Marking tools that need confirmation), else on its first use
//! in the workspace until the person allows it there (`first-use`, with **Always allow**). A
//! confirmed call runs; a declined one is not run and its result is an error with the person's
//! reason.

use super::Engine;
use super::drive::Run;
use crate::card::{Card, CardBody, CardOutcome, CardStatus};
pub(super) use crate::card_text::cut;
use crate::card_text::{ARGUMENTS_MAX, code_block};
use crate::command::input::RUN_TRIMMED;
use crate::confirm::{
    ACTION_MAX, ConfirmDecision, ConfirmSource, ConfirmWhy, ConfirmationData, fallback,
};
use crate::ids::ToolCallId;
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::ConfirmReason;
use crate::plugin::names::PluginId;
use serde_json::Value;

/// What the person answered on the gate's `confirmation` card of a call, once answered:
/// `Ok` to run it, `Err` with the call's error result for a decline. `None` for any other card
/// (or one still pending).
pub(super) fn gate_answer(card: &Card) -> Option<Result<(), String>> {
    let (CardBody::Confirmation(data), Some(CardOutcome::Confirmation(o))) =
        (&card.body, &card.outcome)
    else {
        return None;
    };
    if data.source != ConfirmSource::Gate || card.status == Some(CardStatus::Pending) {
        return None;
    }
    Some(match o.decision {
        ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => Ok(()),
        ConfirmDecision::Declined => {
            let reason = o.reason.as_deref().unwrap_or("no reason given");
            let reason = reason.trim_end_matches('.');
            let tool = data.tool.as_deref().unwrap_or(RUN_TRIMMED);
            Err(match &data.host {
                Some(host) => format!(
                    "The person declined to let {tool} open {host} in your browser page. \
                     Reason: {reason}."
                ),
                None => format!("The person declined to run {tool}. Reason: {reason}."),
            })
        }
    })
}

impl From<ConfirmReason> for ConfirmWhy {
    fn from(reason: ConfirmReason) -> Self {
        match reason {
            ConfirmReason::OutsideWorkspace => ConfirmWhy::OutsideWorkspace,
            ConfirmReason::HardToUndo => ConfirmWhy::HardToUndo,
            ConfirmReason::GrantsReach => ConfirmWhy::GrantsReach,
            ConfirmReason::ChangesWorkspace => ConfirmWhy::ChangesWorkspace,
        }
    }
}

/// What the first-use card adds under the call's arguments.
pub const FIRST_USE_NOTE: &str = "This plugin tool has not run in this workspace yet. \
**Allow once** runs this call; **Always allow** lets this tool run here from now on without \
asking.";

/// Whether a call of `plugin`'s bare `tool` asks on its first use, in a workspace whose grants
/// are `added`: when the plugin is added there and the person has not allowed the tool. A
/// plugin not added asks nothing: the host refuses its call itself.
fn asks_first_use(added: &[PluginGrant], plugin: &PluginId, tool: &str) -> bool {
    added
        .iter()
        .find(|g| &g.plugin == plugin)
        .is_some_and(|g| !g.allowed_tools.contains(tool))
}

impl Engine {
    /// The gate's card for a call of `plugin`'s bare `tool`, read each call so a reload or an
    /// **Always allow** applies at once:
    /// - a tool its manifest marks in `confirm`: on every call, for the manifest's reason;
    /// - any other tool: on its first use in the workspace, until the person allows it there
    ///   with **Always allow** (recorded in the grant, [`PluginGrant::allowed_tools`]). A plugin
    ///   does not choose which of its tools ask (wiki: Plugin abuse review, finding 3).
    ///
    /// `None` when the approval mode asks nothing, the tool was allowed, or no manifest of that
    /// id is found (the host then refuses the call itself).
    pub(super) async fn plugin_gate(
        &self,
        run: &Run,
        id: &ToolCallId,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Option<Card> {
        if !run.choice.approval_mode.asks_important() {
            return None;
        }
        let (name, marked) = {
            let found = self.ports.plugins.found();
            let manifest = found.get(plugin.as_str())?;
            (manifest.name.clone(), manifest.confirm.get(tool).copied())
        };
        let (why, first_use) = match marked {
            Some(reason) => (reason.into(), false),
            None => {
                // Outside a workspace no plugin is added; the host refuses the call itself.
                let ws = run.conv.workspace.as_ref()?;
                // A store that cannot be read asks rather than lets the call through.
                let asks = match self.ports.store.added_plugins(ws).await {
                    Ok(added) => asks_first_use(&added, plugin, tool),
                    Err(_) => true,
                };
                if !asks {
                    return None;
                }
                (ConfirmWhy::FirstUse, true)
            }
        };
        let action = cut(
            &format!("{name}: {tool}").replace(['\n', '\r'], " "),
            ACTION_MAX,
        );
        let mut details = match input {
            Value::Object(o) if o.is_empty() => "No arguments.".to_owned(),
            Value::Null => "No arguments.".to_owned(),
            _ => {
                let pretty = serde_json::to_string_pretty(input).unwrap_or_default();
                code_block(&pretty, "json", ARGUMENTS_MAX)
            }
        };
        if first_use {
            details.push_str("\n\n");
            details.push_str(FIRST_USE_NOTE);
        }
        let data = ConfirmationData {
            source: ConfirmSource::Gate,
            action,
            details,
            why,
            tool: Some(format!("{plugin}.{tool}")),
            host: None,
            first_use,
        };
        let text = fallback(&data);
        Some(self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        ))
    }
}
