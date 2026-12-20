//! `papote.delete_workspace` ([`crate::delete_workspace`]): held on the gate's `confirmation`
//! card at every approval level but one that never asks, the card built from the engine's
//! state; once confirmed (or at once on such a level), [`Engine::delete_workspace`] runs and
//! each of its refusals is an error result.

use super::drive::Run;
use super::tools::ToolStep;
use super::unasked::{not_asked, tool_act};
use super::working_folder::working_folder_in;
use super::{Engine, EngineError};
use crate::card::CardBody;
use crate::confirm;
use crate::conversation::Workspace;
use crate::delete_workspace::{
    DELETE_WORKSPACE, DeleteWorkspaceCall, DeletionPlan, confirmation, deleted, not_trashed,
    own_workspace, parse_delete_workspace, plugin_change, running, unknown_workspace,
};
use crate::ids::{ConversationId, ToolCallId};
use serde_json::Value;
use std::path::Path;

impl Engine {
    /// `papote.delete_workspace`: the gate's card, at every approval level but one that never
    /// asks, where it runs at once unless the level or the Always deny list refuses
    /// `workspace.delete:<slug>`. Refused before any card: bad params, the calling
    /// conversation's own workspace, an unknown workspace.
    pub(super) async fn delete_workspace_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let (call, ws) = match self.deletion_target(run, input).await {
            Ok(found) => found,
            Err(e) => return ToolStep::error(e),
        };
        let plan = match self.deletion_plan(&call, &ws).await {
            Ok(plan) => plan,
            Err(EngineError::Conflict(refused)) => return ToolStep::error(refused),
            Err(e) => return ToolStep::error(e.to_string()),
        };
        let acts = [
            format!("workspace.delete:{}", call.workspace),
            tool_act(DELETE_WORKSPACE),
        ];
        match self.unasked(run, &acts) {
            Some(Ok(())) => return not_asked(self.apply_delete_workspace_call(run, input).await),
            Some(Err(refused)) => return ToolStep::error(refused),
            None => {}
        }
        let data = confirmation(&plan);
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        ToolStep::Show(Box::new(card))
    }

    /// Runs a `papote.delete_workspace` call the person confirmed on the gate's card. The
    /// checks are made again: the state may have changed while the card waited.
    pub(super) async fn apply_delete_workspace_call(&self, run: &Run, input: &Value) -> ToolStep {
        let (call, ws) = match self.deletion_target(run, input).await {
            Ok(found) => found,
            Err(e) => return ToolStep::error(e),
        };
        let conversations = match self.ports.store.conversations(&call.workspace).await {
            Ok(list) => list,
            Err(e) => return ToolStep::error(e.to_string()),
        };
        match self
            .delete_workspace(&call.workspace, call.delete_folder)
            .await
        {
            Ok(()) => {
                let trashed = ws.folder.as_deref().filter(|_| call.delete_folder);
                ToolStep::Done {
                    content: deleted(&ws.name, conversations.len(), trashed),
                    is_error: false,
                }
            }
            Err(EngineError::WorkspaceRunning {
                conversations: ids, ..
            }) => ToolStep::error(running(&ws.name, &titles(&conversations, &ids))),
            Err(EngineError::Busy) => ToolStep::error(plugin_change(&ws.name)),
            Err(EngineError::FolderNotTrashed { message, .. }) => {
                ToolStep::error(not_trashed(&ws.name, &message))
            }
            Err(EngineError::NotFound { .. }) => {
                ToolStep::error(unknown_workspace(&call.workspace))
            }
            Err(EngineError::Conflict(refused)) => ToolStep::error(refused),
            Err(e) => ToolStep::error(e.to_string()),
        }
    }

    /// The call, checked, and the workspace it names; the error is the result text. The
    /// calling conversation's own workspace is refused.
    async fn deletion_target(
        &self,
        run: &Run,
        input: &Value,
    ) -> Result<(DeleteWorkspaceCall, Workspace), String> {
        let call = parse_delete_workspace(input)?;
        let ws = match self.workspace(&call.workspace).await {
            Ok(ws) => ws,
            Err(EngineError::NotFound { .. }) => return Err(unknown_workspace(&call.workspace)),
            Err(e) => return Err(e.to_string()),
        };
        if run.conv.workspace.as_ref() == Some(&call.workspace) {
            return Err(own_workspace(&ws.name));
        }
        Ok((call, ws))
    }

    /// What the card says, read now from the store: the conversations that move and, when the
    /// folder goes, the working folders of those conversations inside it. A folder that is or
    /// holds another workspace's is refused here, before any card.
    async fn deletion_plan(
        &self,
        call: &DeleteWorkspaceCall,
        ws: &Workspace,
    ) -> Result<DeletionPlan, EngineError> {
        if let Some(folder) = ws.folder.as_deref().filter(|_| call.delete_folder) {
            self.refuse_others_inside(ws, folder).await?;
        }
        let conversations = self.ports.store.conversations(&call.workspace).await?;
        let working_folders = match &ws.folder {
            Some(root) if call.delete_folder => conversations
                .iter()
                .filter(|c| c.working_folder.is_some())
                .map(|c| working_folder_in(c, Path::new(root)))
                .filter(|p| p.as_path() != Path::new(root))
                .map(|p| p.display().to_string())
                .collect(),
            _ => Vec::new(),
        };
        Ok(DeletionPlan {
            name: ws.name.clone(),
            conversations: conversations.len(),
            folder: ws.folder.clone(),
            working_folders,
            delete_folder: call.delete_folder,
        })
    }
}

/// The titles of the conversations `ids`, among `conversations`, in the order of `ids`.
fn titles(
    conversations: &[crate::conversation::Conversation],
    ids: &[ConversationId],
) -> Vec<String> {
    ids.iter()
        .map(|id| {
            conversations
                .iter()
                .find(|c| &c.id == id)
                .map(|c| c.title.trim())
                .filter(|t| !t.is_empty())
                .unwrap_or(super::bell::UNTITLED)
                .to_owned()
        })
        .collect()
}
