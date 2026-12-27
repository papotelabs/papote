//! `papote.create_workspace` ([`crate::create_workspace`]): makes the folder through the
//! server's [`WorkspaceFolders`], records the workspace as `workspace.create` does, and moves
//! the calling conversation into it. The move is the call's header change, saved with its
//! result by the turn ([`ToolStep::Header`]): the turn goes on, and from its next step the
//! tools, plugins and instructions are the workspace's. The conversation's session at an
//! outside agent (Claude Code) is dropped with the move: the agent then runs in the workspace's
//! folder, so its next segment opens a new session, read from Papote's record
//! ([`super::outside`]).

use super::drive::Run;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::create_workspace::{
    CreateWorkspaceCall, FolderPlan, WorkspaceFolders, created, parse_create_workspace, plan_folder,
};
use serde_json::Value;
use std::sync::Arc;

fn failed(content: impl Into<String>) -> ToolStep {
    ToolStep::Done {
        content: content.into(),
        is_error: true,
    }
}

impl Engine {
    /// Where `papote.create_workspace` reads the default folder and makes, checks or clones
    /// a workspace's folder, and where `workspace.delete` trashes one: the server's disk. By default
    /// [`crate::create_workspace::NoWorkspaceFolders`], which refuses every call.
    pub fn with_workspace_folders(mut self, folders: Arc<dyn WorkspaceFolders>) -> Self {
        self.folders = folders;
        self
    }

    /// `papote.create_workspace`. Unknown in a workspace (it was not offered there). Every
    /// refusal is an error result for the model; a folder made for a workspace that could not
    /// then be recorded is undone.
    pub(super) async fn create_workspace_tool(&self, run: &Run, input: &Value) -> ToolStep {
        if run.conv.workspace.is_some() {
            return failed(format!(
                "unknown tool: {}",
                crate::create_workspace::CREATE_WORKSPACE
            ));
        }
        let call = match parse_create_workspace(input) {
            Ok(call) => call,
            Err(e) => return failed(e),
        };
        match self.create_and_move(run, call).await {
            Ok(step) => step,
            Err(e) => failed(e),
        }
    }

    /// The tool's work once the call is read; the error is the result text.
    async fn create_and_move(
        &self,
        run: &Run,
        call: CreateWorkspaceCall,
    ) -> Result<ToolStep, String> {
        let slug = self
            .free_slug_for(&call.name)
            .await
            .map_err(|e| e.to_string())?;
        let root = match call.folder.needs_root() {
            true => self.folders.root().await,
            false => None,
        };
        let plan = plan_folder(&call.folder, root.as_deref(), &slug)?;
        let made = self.folders.make(&plan).await.map_err(|e| e.to_string())?;
        let ws = match self
            .create_workspace(&call.name, Some(made.path.clone()))
            .await
        {
            Ok(ws) => ws,
            Err(e) => {
                self.folders.discard(&made).await;
                return Err(e.to_string());
            }
        };
        let mut conv = run.conv.clone();
        self.move_header(&mut conv, &ws.slug)
            .map_err(|e: EngineError| e.to_string())?;
        // An outside agent keeps a session by the folder it ran in, which is the workspace's
        // from here on: Home's session would not be found there.
        conv.outside_session = None;
        let cloned = match &plan {
            FolderPlan::Clone { url, .. } => Some(url.as_str()),
            FolderPlan::New { .. } | FolderPlan::Open { .. } => None,
        };
        Ok(ToolStep::Header {
            content: created(&ws.name, &ws.slug, &made.path, cloned),
            conv: Box::new(conv),
        })
    }
}
