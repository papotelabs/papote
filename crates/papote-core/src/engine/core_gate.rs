//! The gate of the core tools that change conversations, workspaces or plugin sources
//! (`papote.delete_conversation`, `papote.edit_conversation`, `papote.set_conversation_state`,
//! `papote.reload_plugin_source`, `papote.create_workspace`, [`is_judged_core_tool`]): each
//! call is the act `tool:<name>` at the size the Risk sizes table gives it, judged by the
//! turn's level and the workspace's Always deny list, as a plugin's tool is. Allow runs it, Ask
//! holds it on the gate's `confirmation` card (once confirmed it runs, and a Deny added while
//! the card waited refuses it), Deny refuses it. A large call that only the level's Everything
//! else allows asks too, on every level that asks at all (*Only most important*), as a large
//! plugin tool does ([`Engine::large_needs_card`]).

use super::Engine;
use super::child_gate::child_tool_act;
use super::core_tools::failed;
use super::drive::Run;
use super::tools::ToolStep;
use crate::add_plugin_source::RELOAD_PLUGIN_SOURCE;
use crate::card::CardBody;
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData, fallback};
use crate::create_workspace::CREATE_WORKSPACE;
use crate::delete_conversation::{DELETE_CONVERSATION, parse_delete};
use crate::ids::ToolCallId;
use crate::permission_items::{Act, Matched, Size, State, Verdict};
use crate::plugin::manifest::BackendKind;
use crate::prepared_tools::DELETE_PREPARED;
use crate::tool_gate::is_judged_core_tool;
use serde_json::Value;

impl Engine {
    /// What `run`'s level says about the call of the core tool `name` with `input`; `None` for
    /// a tool that is not judged this way. Its size is the Risk sizes table's
    /// ([`crate::permission_items::RiskSizes::size_of`]), the one source the person edits; a
    /// reload of a source whose plugin has a native backend (which runs as the person, with no
    /// sandbox), or one whose plugin cannot be told, is large whatever the table says.
    pub(super) async fn core_tool_verdict(
        &self,
        run: &Run,
        name: &str,
        input: &Value,
    ) -> Option<Verdict> {
        if !is_judged_core_tool(name) {
            return None;
        }
        let Ok(act) = Act::parse(&format!("tool:{name}")) else {
            return Some(Verdict {
                state: State::Ask,
                once_a_turn: false,
                matched: Matched::EverythingElse,
            });
        };
        let mut size = run.sizes.size_of(act.item());
        if name == RELOAD_PLUGIN_SOURCE && self.reloads_native(run, input).await {
            size = size.max(Size::Large);
        }
        let here = run.level_here();
        let verdict = here.level.decide_item(act.item(), &here.always_deny, size);
        // A large one only Everything else allows still asks where a card can be shown.
        Some(if self.large_needs_card(run, &verdict, size) {
            Verdict {
                state: State::Ask,
                ..verdict
            }
        } else {
            verdict
        })
    }

    /// Whether the source a `papote.reload_plugin_source` call with `input` reads holds a plugin
    /// with a native backend, as its `plugin.json` says now (what the reload puts in force).
    /// True when that cannot be told: a folder of several plugins, a manifest that does not
    /// read. False for a call the reload itself refuses (no such source, outside the folder).
    async fn reloads_native(&self, run: &Run, input: &Value) -> bool {
        let Some(ws) = &run.conv.workspace else {
            return false;
        };
        let Ok((_, folder)) = self.reload_target(ws, input).await else {
            return false;
        };
        match self.folder_manifest(&folder).await {
            Some(m) => m.backend_kind() == Some(BackendKind::Native),
            None => true,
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
        // Waiting for, stopping and closing a conversation the caller started: their own acts.
        if child_tool_act(name).is_some() {
            return self.child_tool_gate(run, id, name, input).await;
        }
        match self.core_tool_verdict(run, name, input).await?.state {
            State::Allow => None,
            State::Deny => Some(failed(format!(
                "refused by the agent's approval level: {name} is not allowed here"
            ))),
            // Each preset by its title, the card bound to the rows it names.
            State::Ask if name == DELETE_PREPARED => {
                Some(self.delete_prepared_card(run, id, input).await)
            }
            State::Ask => {
                let why = if name == DELETE_CONVERSATION {
                    ConfirmWhy::HardToUndo
                } else {
                    ConfirmWhy::ChangesWorkspace
                };
                let (action, details) = self.core_card_text(name, input).await;
                let data = ConfirmationData {
                    tool: Some(name.to_owned()),
                    ..ConfirmationData::of(ConfirmSource::Gate, action, details, why)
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

    /// The gate card's action and details for a call of `name`: its arguments, and for a
    /// deletion the conversation's title too (hidden characters shown as escapes), so the
    /// person knows which one goes without reading an id.
    async fn core_card_text(&self, name: &str, input: &Value) -> (String, String) {
        let arguments = super::gate::arguments_details(input);
        let title = match parse_delete(input) {
            Ok(conv) if name == DELETE_CONVERSATION => {
                match self.ports.store.conversation(&conv).await {
                    Ok(Some(c)) => Some(crate::card_text::visible(&c.title)),
                    _ => None,
                }
            }
            _ => None,
        };
        match title {
            Some(title) => (
                super::gate::cut(
                    &format!("Delete the conversation “{title}”").replace(['\n', '\r'], " "),
                    ACTION_MAX,
                ),
                format!(
                    "The conversation {} goes, with its messages.\n\n{arguments}",
                    crate::card_text::code_span(&title)
                ),
            ),
            None => (
                super::gate::cut(&format!("Run {name}"), ACTION_MAX),
                arguments,
            ),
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
        if let Some(v) = self.core_tool_verdict(run, name, input).await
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
