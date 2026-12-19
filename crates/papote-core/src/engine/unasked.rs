//! The cards Papote shows on every approval level but one that never asks
//! ([`crate::permission_items::ApprovalLevel::never_asks`], *Never ask*): adding a plugin's
//! source, proposing a plugin, linking an MCP server, a message into another conversation, the
//! security settings, a move to a looser level, a large account scope. On a level that never
//! asks each goes ahead at once, as if the person had confirmed it, and its result says it was
//! not asked. A Deny still refuses: a row of the level, the workspace's Always deny list.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use crate::permission_items::State;

/// What a result adds when its card was not shown because the conversation never asks.
pub(crate) const NOT_ASKED: &str = "(Not asked: this conversation's approval level never asks.)";

/// The act a call of the core tool `name` is judged by on a level that never asks:
/// `tool:papote.send_message`, so a Deny row or an Always deny item on it refuses the call.
pub(super) fn tool_act(name: &str) -> String {
    format!("tool:{name}")
}

/// `step` with [`NOT_ASKED`] after its result, when it succeeded.
pub(super) fn not_asked(step: ToolStep) -> ToolStep {
    match step {
        ToolStep::Done {
            mut content,
            is_error: false,
        } => {
            content.push_str("\n\n");
            content.push_str(NOT_ASKED);
            ToolStep::Done {
                content,
                is_error: false,
            }
        }
        other => other,
    }
}

impl Engine {
    /// What a card shown on every level but one that never asks comes to: `None` to show it
    /// (the level asks at all), else `Ok` to go ahead with no card, or `Err` with the call's
    /// error when the level or the Always deny list refuses one of `acts`
    /// (`plugin.add:docker`, `tool:papote.send_message`).
    pub(super) fn unasked(&self, run: &Run, acts: &[String]) -> Option<Result<(), String>> {
        if !self.never_asks(run) {
            return None;
        }
        Some(
            match acts
                .iter()
                .find(|a| self.judge(run, a).state == State::Deny)
            {
                Some(act) => Err(format!(
                    "refused by the agent's approval level: {act} is not allowed here"
                )),
                None => Ok(()),
            },
        )
    }
}
