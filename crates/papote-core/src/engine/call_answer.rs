//! A tool call that has a card of this turn: the gate's card lets it run (or declines it), any
//! other card's answer is the call's result.

use super::Engine;
use super::drive::Run;
use super::tools::{ToolStep, plugin_tool, unknown};
use crate::ask::answer_text;
use crate::card::{Card, CardBody, CardOutcome, CardStatus};
use crate::confirm;
use crate::history::CUT_OFF;
use crate::ids::ToolCallId;
use crate::plugin::run::{RUN_START, RUN_STOP};
use crate::plugin::terminal::TERMINAL_CREATE;
use crate::propose::result_text;
use serde_json::Value;

impl Engine {
    /// The step of a call whose card is `card`.
    pub(super) async fn answered_call(
        &self,
        run: &Run,
        cards: &[Card],
        card: &Card,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> ToolStep {
        match super::gate::gate_answer(card) {
            Some(_) if !card_holds(card, name) || !one_call(run, id, name, input) => {
                ToolStep::error(reused_id(id))
            }
            Some(Ok(())) => self.allowed_call(run, cards, card, id, name, input).await,
            Some(Err(declined)) => ToolStep::error(declined),
            None => match (&card.body, &card.outcome) {
                (CardBody::Question(data), Some(CardOutcome::Question(o)))
                    if o.answers.iter().any(|a| !a.attachments.is_empty()) =>
                {
                    self.question_result(&run.conv.id, data, o).await
                }
                _ => card_result(card),
            },
        }
    }

    /// A call the gate let through runs now, unless a restart cut it off mid-run: it may have
    /// partly run, so not again.
    async fn allowed_call(
        &self,
        run: &Run,
        cards: &[Card],
        card: &Card,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> ToolStep {
        if run.turn.interrupted {
            return ToolStep::error(CUT_OFF);
        }
        if super::command::is_command_tool(name) {
            return self.command_tool(run, cards, id, name, input, true).await;
        }
        match name {
            crate::settings_tool::SET_SETTINGS => self.apply_settings_call(run, input).await,
            crate::agent_defaults_tool::SET_AGENT_DEFAULTS => {
                self.apply_agent_defaults_call(run, card, id, input).await
            }
            crate::global_settings_tool::SET_GLOBAL_SETTINGS => {
                self.apply_global_settings_call(run, card, id, input).await
            }
            crate::security_settings_tool::SET_SECURITY_SETTINGS => {
                self.apply_security_settings_call(run, card, id, input)
                    .await
            }
            crate::conversation_level_tool::SET_CONVERSATION_LEVEL => {
                self.apply_conversation_level_call(run, card, id, input)
                    .await
            }
            crate::permission_tools::REQUEST_PERMISSION => {
                self.apply_permission_call(run, input).await
            }
            crate::request_tool::REQUEST_TOOL => self.apply_request_tool_call(run, id, input).await,
            crate::delete_workspace::DELETE_WORKSPACE => {
                self.apply_delete_workspace_call(run, input).await
            }
            crate::add_plugin_source::ADD_PLUGIN_SOURCE => {
                self.apply_add_plugin_source_call(run, input).await
            }
            crate::restart_plugin::RESTART_PLUGIN => {
                self.apply_restart_plugin_call(run, input).await
            }
            crate::send_message::SEND_MESSAGE => self.apply_send_message_call(run, input).await,
            crate::prepared_tools::SET_PREPARED => {
                self.apply_prepared_call(run, card, id, input).await
            }
            crate::prepared_tools::DELETE_PREPARED => {
                self.apply_delete_prepared_call(run, card, id, input).await
            }
            crate::start_tools::WAIT_CONVERSATION
            | crate::start_tools::STOP_CONVERSATION
            | crate::start_tools::CLOSE_CONVERSATION => {
                self.run_confirmed_child_tool(run, name, input).await
            }
            _ if crate::tool_gate::is_judged_core_tool(name) => {
                self.run_confirmed_core_tool(run, id, name, input).await
            }
            crate::call_agent::CALL_AGENT => match crate::call_agent::parse_call(input) {
                Ok(plan) => ToolStep::Agent(Box::new(plan)),
                Err(e) => ToolStep::error(e),
            },
            _ => {
                if let Some((plugin, tool)) = plugin_tool(name)
                    && let Err(refused) = self.recheck_plugin_tool(run, &plugin, &tool).await
                {
                    return ToolStep::error(refused);
                }
                match self.allowed_link_step(run, name).await {
                    Some(step) => step,
                    None => match plugin_tool(name) {
                        Some((plugin, tool)) => ToolStep::Plugin { plugin, tool },
                        None => unknown(name),
                    },
                }
            }
        }
    }
}

/// Whether the gate's `card` was raised for a call of the tool `name`: its `tool` is `name`,
/// or it is the Terminal gate's card (`terminal.create`) or the Runner's (`run.start`,
/// `run.stop`), which hold whichever plugin tool created the session or started or stopped the
/// run. A provider that reuses a call id within a turn must not run another
/// tool under the card the person answered for the first.
fn card_holds(card: &Card, name: &str) -> bool {
    let CardBody::Confirmation(data) = &card.body else {
        return false;
    };
    match data.tool.as_deref() {
        Some(TERMINAL_CREATE | RUN_START | RUN_STOP) => plugin_tool(name).is_some(),
        Some(tool) => tool == name,
        None => false,
    }
}

/// Whether every call of this turn with the id `id` is this one, `name` with `input`: the
/// card was raised for the call that first had the id, and a provider that reuses it with
/// other arguments must not run them under the answer the person gave for the first. A
/// resumed call is the saved one, so it passes.
fn one_call(run: &Run, id: &ToolCallId, name: &str, input: &Value) -> bool {
    run.history
        .iter()
        .filter(|m| m.turn_id == run.turn.id)
        .flat_map(|m| m.tool_calls())
        .filter(|(call, _, _)| *call == id)
        .all(|(_, called, with)| called == name && with == input)
}

/// The error result of a call whose id an earlier call of another tool, or of the same tool
/// with other arguments, used in this turn.
pub(super) fn reused_id(id: &ToolCallId) -> String {
    format!(
        "the call id {} was already used in this turn by another call: not run. Give each \
         call its own id.",
        id.0
    )
}

/// The result a card that is not the gate's gives its call: its answer, still waiting, or an
/// error when it expired or holds no answer of its kind.
fn card_result(card: &Card) -> ToolStep {
    let done = |content: String| ToolStep::Done {
        content,
        is_error: false,
    };
    match (&card.body, card.status, &card.outcome) {
        (_, Some(CardStatus::Pending), _) => ToolStep::StillWaiting,
        (CardBody::Question(data), _, Some(CardOutcome::Question(o))) => {
            done(answer_text(data, &o.answers))
        }
        (CardBody::Confirmation(_), _, Some(CardOutcome::Confirmation(o))) => {
            done(confirm::result_text(o))
        }
        (CardBody::AddPlugin(data), _, Some(CardOutcome::AddPlugin(o))) => {
            let (content, is_error) = result_text(data, o);
            ToolStep::Done { content, is_error }
        }
        (CardBody::LinkMcp(data), _, Some(CardOutcome::LinkMcp(o))) => {
            let (content, is_error) = crate::link_mcp::result_text(data, o);
            ToolStep::Done { content, is_error }
        }
        (CardBody::Lessons(data), _, Some(CardOutcome::Lessons(o))) => {
            done(crate::learn::lesson::result_text(data, o))
        }
        (_, Some(CardStatus::Expired), _) => {
            ToolStep::error("the turn expired before the person answered")
        }
        _ => ToolStep::error("the card of this call has no answer"),
    }
}
