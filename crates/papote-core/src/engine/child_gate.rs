//! What the approval level says of an act on a conversation the caller started (its child,
//! directly or through ones it started: [`Engine::started_by`]): the acts `conversation.child:start`
//! (`papote.call_agent` in mode `start`), `send` (`papote.send_message`), `stop`, `close` and
//! `wait` (the tools of the same names), each a permission of its own with its own Risk sizes
//! row, so a level can let an agent steer what it started and still ask about any other
//! conversation. The tools' own rows (`tool:papote.send_message`…) judge the acts on every other
//! conversation, and a child on another approval level than its caller's.
//!
//! Allow runs the call, Ask holds it on the gate's `confirmation` card (once confirmed it runs,
//! and a Deny added while the card waited refuses it), Deny refuses it. A Deny of the Always
//! deny list refuses it on every level.

use super::Engine;
use super::core_tools::failed;
use super::drive::Run;
use super::tools::ToolStep;
use crate::card::CardBody;
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData, fallback};
use crate::conversation::Conversation;
use crate::ids::ToolCallId;
use crate::permission_items::State;
use crate::start_tools::{
    CLOSE_CONVERSATION, STOP_CONVERSATION, WAIT_CONVERSATION, parse_control, parse_wait,
};
use serde_json::Value;

/// The act of `conversation.child:<act>` a call of the control tool `name` is: `wait`, `stop` or
/// `close`; `None` for any other tool.
pub(super) fn child_tool_act(name: &str) -> Option<&'static str> {
    match name {
        WAIT_CONVERSATION => Some("wait"),
        STOP_CONVERSATION => Some("stop"),
        CLOSE_CONVERSATION => Some("close"),
        _ => None,
    }
}

/// The error of a call a level refuses, naming the act.
pub(super) fn child_refused(act: &str) -> String {
    format!("refused by the agent's approval level: conversation.child:{act} is not allowed here")
}

impl Engine {
    /// What `run`'s level says of the act `conversation.child:<act>`.
    pub(super) fn child_state(&self, run: &Run, act: &str) -> State {
        self.judge(run, &format!("conversation.child:{act}")).state
    }

    /// Whether `target` is a child of `run`'s conversation as far as the level is concerned: it
    /// was started by the conversation, directly or through its own started ones, and runs on
    /// the approval level the sender runs under now (the person may have changed either since
    /// the start). On any other level a message could do what the sender's own level would ask
    /// about, so the target is judged as any other conversation.
    pub(super) async fn is_child_here(
        &self,
        run: &Run,
        target: &Conversation,
    ) -> Result<bool, String> {
        match self.started_by(&run.conv.id, target).await {
            Ok(started) => Ok(started && target.approval_mode == run.approval_mode()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// The step that stops a call of `papote.wait_conversation`, `papote.stop_conversation` or
    /// `papote.close_conversation` before it runs: the error of a Deny, or the gate's card of an
    /// Ask. `None` when the level lets the call through, and for a call the tool itself refuses
    /// (bad params, a conversation the caller did not start: no card for what cannot run).
    pub(super) async fn child_tool_gate(
        &self,
        run: &Run,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> Option<ToolStep> {
        let act = child_tool_act(name)?;
        let conv = match name {
            WAIT_CONVERSATION => parse_wait(input).ok()?.0,
            _ => parse_control(input).ok()?,
        };
        let target = self.started_target(run, name, &conv).await.ok()?;
        match self.child_state(run, act) {
            State::Allow => None,
            State::Deny => Some(failed(child_refused(act))),
            State::Ask => {
                let title = crate::card_text::visible(&target.title).replace(['\n', '\r'], " ");
                let verb = match act {
                    "wait" => "Wait for",
                    "stop" => "Stop",
                    _ => "Close",
                };
                let data = ConfirmationData {
                    tool: Some(name.to_owned()),
                    ..ConfirmationData::of(
                        ConfirmSource::Gate,
                        super::gate::cut(
                            &format!("{verb} the conversation “{title}” you started"),
                            ACTION_MAX,
                        ),
                        super::gate::arguments_details(input),
                        ConfirmWhy::ChangesWorkspace,
                    )
                };
                let text = fallback(&data);
                let card = self.new_card(
                    &run.turn,
                    Some(id.clone()),
                    CardBody::Confirmation(data),
                    text,
                );
                Some(ToolStep::Show(Box::new(card)))
            }
        }
    }

    /// Runs a call of a control tool the person confirmed on the gate's card, unless a Deny was
    /// added while the card waited.
    pub(super) async fn run_confirmed_child_tool(
        &self,
        run: &Run,
        name: &str,
        input: &Value,
    ) -> ToolStep {
        let Some(act) = child_tool_act(name) else {
            return failed(format!("unknown tool: {name}"));
        };
        if self.child_state(run, act) == State::Deny {
            return failed(format!(
                "{} any more (denied while the card waited)",
                child_refused(act)
            ));
        }
        match name {
            WAIT_CONVERSATION => self.wait_conversation_tool(run, input).await,
            STOP_CONVERSATION => self.stop_conversation_tool(run, input).await,
            _ => self.close_conversation_tool(run, input).await,
        }
    }
}
