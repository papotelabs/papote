//! The `workspace.list`, `workspace.create`, `workspace.rename` and `workspace.delete` methods.
//! Each change is published on the topic `workspaces` (`set ["workspaces", slug]`, `null` on
//! deletion), so every open window's list follows it.
//!
//! Codes: `-32602` for an empty name or a folder that is not an absolute path to an existing
//! folder, with [`crate::error_data::WorkspaceCreateFieldData`] naming the field (the name
//! first when both are wrong; none for malformed params); `-32001` (`unknown-workspace`); `-32002` with
//! [`crate::error_data::WorkspaceDeleteRefusalData`] when a conversation of the workspace has a
//! turn in progress, or when its folder was asked to go to the trash and the trash refused;
//! `-32003` while a change of its plugins is under way.

use crate::error_data::{WorkspaceCreateField, WorkspaceCreateFieldData, data};
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::conversation::Workspace;
use papote_core::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// `workspace.create` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct WorkspaceCreateParams {
    /// Its display name, trimmed; not empty. The slug is derived from it, lowercase, with
    /// `-2`, `-3`, … when taken, and never changes after.
    pub name: String,
    /// Its folder on this machine: an absolute path to an existing folder, checked as
    /// `settings.set` checks `settings.folder`. Absent or `null`: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
}

/// `workspace.create` and `workspace.rename` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceResult {
    /// The workspace as saved.
    pub workspace: Workspace,
}

/// `workspace.rename` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct WorkspaceRenameParams {
    /// The workspace; its slug stays.
    pub workspace: WorkspaceSlug,
    /// Its new display name, trimmed; not empty.
    pub name: String,
}

/// `workspace.delete` params; the result is `{}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceDeleteParams {
    /// The workspace. Its conversations move to no workspace.
    pub workspace: WorkspaceSlug,
    /// Also move the workspace's folder to the system trash (the Recycle Bin on Windows),
    /// after its plugin processes stop, which may hold files in it. Never deleted for good:
    /// when the trash refuses (a network drive), the workspace is kept whole and the call
    /// answers `-32002` with [`crate::error_data::WorkspaceDeleteRefusalData::Folder`]; a folder already gone is
    /// no refusal. Absent or `false`: the folder is left on disk.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub delete_folder: bool,
}

/// What `workspace.create` answers for a name that is blank once trimmed.
const BLANK_NAME: &str = "Give the workspace a name.";

/// A `-32602` refusal of `workspace.create` about `field`, said by `message`.
fn field_refused(field: WorkspaceCreateField, message: String) -> RpcError {
    RpcError {
        code: codes::INVALID_PARAMS,
        message,
        data: data(&WorkspaceCreateFieldData { field }),
    }
}

impl App {
    /// The `workspace.*` methods: `.list`, `.create`, `.rename` and `.delete`; `None` for another
    /// method.
    pub(crate) async fn call_workspace_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "workspace.list" => match self.engine.workspaces().await {
                Ok(workspaces) => to_json(crate::rpc::WorkspaceListResult { workspaces }),
                Err(e) => Err(e.into()),
            },
            "workspace.create" => self.workspace_create(params).await,
            "workspace.rename" => self.workspace_rename(params).await,
            "workspace.delete" => self.workspace_delete(params).await,
            _ => return None,
        })
    }

    async fn workspace_create(&self, params: Value) -> Result<Value, RpcError> {
        let p: WorkspaceCreateParams = parse_params(params)?;
        // Checked here, in the form's order, so the refusal names its field; the engine keeps
        // its own checks for its other callers.
        if p.name.trim().is_empty() {
            return Err(field_refused(WorkspaceCreateField::Name, BLANK_NAME.into()));
        }
        if let Some(folder) = &p.folder
            && let Some(why) = crate::workspace_folder::problem(folder).await
        {
            return Err(field_refused(WorkspaceCreateField::Folder, why));
        }
        let workspace = self.engine.create_workspace(&p.name, p.folder).await?;
        to_json(&WorkspaceResult { workspace })
    }

    async fn workspace_rename(&self, params: Value) -> Result<Value, RpcError> {
        let p: WorkspaceRenameParams = parse_params(params)?;
        let workspace = self.engine.rename_workspace(&p.workspace, &p.name).await?;
        to_json(&WorkspaceResult { workspace })
    }

    async fn workspace_delete(&self, params: Value) -> Result<Value, RpcError> {
        let p: WorkspaceDeleteParams = parse_params(params)?;
        // Its Activity rows go with it, and nothing of it is kept in memory or written later:
        // the writer is held throughout, so a flush under way cannot write them back.
        let deleted = self.activity_writer.hold(async {
            self.engine
                .delete_workspace(&p.workspace, p.delete_folder)
                .await?;
            self.activity.forget(&p.workspace);
            Ok::<_, RpcError>(())
        });
        deleted.await?;
        // Its automations' rows went with it, their runs marked: their conversations go now.
        self.automations.workspace_deleted(&p.workspace).await;
        Ok(json!({}))
    }
}
