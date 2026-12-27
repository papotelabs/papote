//! The gate of the core tools that change conversations, workspaces or plugin sources
//! (`papote.delete_conversation`, `papote.edit_conversation`, `papote.set_conversation_state`,
//! `papote.reload_plugin_source`, `papote.create_workspace`, [`core_tool_size`]): each call is the
//! act `tool:<name>` at the tool's size, judged by the turn's level and the workspace's Always
//! deny list, as a plugin's tool is. Allow runs it, Ask holds it on the gate's `confirmation`
//! card (once confirmed it runs, and a Deny added while the card waited refuses it), Deny
//! refuses it.

use super::Engine;
use super::core_tools::failed;
use super::drive::Run;
use super::tools::ToolStep;
use crate::add_plugin_source::RELOAD_PLUGIN_SOURCE;
use crate::card::CardBody;
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData, fallback};
use crate::create_workspace::CREATE_WORKSPACE;
use crate::delete_conversation::DELETE_CONVERSATION;
use crate::ids::ToolCallId;
use crate::permission_items::{Act, Matched, Size, State, Verdict};
use crate::plugin::manifest::BackendKind;
use crate::tool_gate::core_tool_size;
use serde_json::Value;

impl Engine {
    /// What `run`'s level says about a call of the core tool `name`; `None` for a tool that is
    /// not judged this way. A reload of a source is large when a plugin with a native backend
    /// (which runs as the person, with no sandbox) is added to the workspace, or when that
    /// cannot be told.
    pub(super) async fn core_tool_verdict(&self, run: &Run, name: &str) -> Option<Verdict> {
        let mut size = core_tool_size(name)?;
        if name == RELOAD_PLUGIN_SOURCE && self.native_backend_added(run).await {
            size = size.max(Size::Large);
        }
        Some(match Act::parse(&format!("tool:{name}")) {
            Ok(act) => {
                let here = run.level_here();
                here.level
                    .decide_declared(&act, &here.always_deny, &run.sizes, size)
            }
            Err(_) => Verdict {
                state: State::Ask,
                once_a_turn: false,
                matched: Matched::EverythingElse,
            },
        })
    }

    /// Whether a plugin with a native backend is added to `run`'s workspace; true when the
    /// record cannot be read.
    async fn native_backend_added(&self, run: &Run) -> bool {
        let Some(ws) = &run.conv.workspace else {
            return false;
        };
        match self.ports.store.added_plugins(ws).await {
            Ok(added) => added.iter().any(|g| g.backend == BackendKind::Native),
            Err(_) => true,
        }
    }

    /// The step that stops a call of the core tool `name` before it runs: the error of a Deny,
    /// or the gate's card of an Ask; `None` when the tool is not judged this way or its level
    /// lets the call through.
    pub(super) async fn core_tool_gate(
        &self,
        run: &Run,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> Option<ToolStep> {
        match self.core_tool_verdict(run, name).await?.state {
            State::Allow => None,
            State::Deny => Some(failed(format!(
                "refused by the agent's approval level: {name} is not allowed here"
            ))),
            State::Ask => {
                let why = if name == DELETE_CONVERSATION {
                    ConfirmWhy::HardToUndo
                } else {
                    ConfirmWhy::ChangesWorkspace
                };
                let data = ConfirmationData {
                    tool: Some(name.to_owned()),
                    ..ConfirmationData::of(
                        ConfirmSource::Gate,
                        super::gate::cut(&format!("Run {name}"), ACTION_MAX),
                        super::gate::arguments_details(input),
                        why,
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

    /// Runs a call of the core tool `name` the person confirmed on the gate's card, unless a
    /// Deny was added while the card waited.
    pub(super) async fn run_confirmed_core_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> ToolStep {
        if let Some(v) = self.core_tool_verdict(run, name).await
            && v.state == State::Deny
        {
            return failed(format!(
                "refused by the agent's approval level: {name} is not allowed here any more \
                 (denied while the card waited)"
            ));
        }
        if name == CREATE_WORKSPACE {
            return self.create_workspace_tool(run, input).await;
        }
        match &run.conv.workspace {
            Some(ws) => self.workspace_tool(run, ws, id, name, input, &[]).await,
            None => failed(format!("unknown tool: {name}")),
        }
    }
}
