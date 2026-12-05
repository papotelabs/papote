//! `general.get` and `general.set`: the Papote-wide settings of this computer
//! ([`papote_core::general`], Settings › General). No workspace.
//!
//! A change is written before it is answered, then every window hears `general.changed` with
//! the whole [`GeneralSettingsView`], the window that made it included. Codes: `-32602` for a
//! folder that is not an absolute local path or names a file; `-32603` when the file cannot be
//! written (nothing changed).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::general::GeneralSettings;
use papote_core::plugin::granted_roots::is_network_path;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use ts_rs::TS;

/// `general.get` params: none. Answers [`papote_core::general::GeneralSettingsView`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct GeneralGetParams {}

/// `general.set` params: the whole settings. Answers the
/// [`papote_core::general::GeneralSettingsView`] after the change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct GeneralSetParams {
    /// "New workspaces go in": an absolute local folder, made when first needed; `null` puts
    /// the default back (the home folder and `Papote`).
    pub new_workspaces_folder: Option<String>,
}

impl App {
    /// `general.*` methods; `None` for another method.
    pub(crate) async fn call_general_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let result = match method {
            "general.get" => self.general_get(params),
            "general.set" => self.general_set(params).await,
            _ => return None,
        };
        Some(result)
    }

    fn general_get(&self, params: Value) -> Result<Value, RpcError> {
        let _: GeneralGetParams = parse_params(params)?;
        to_json(self.general.view())
    }

    async fn general_set(&self, params: Value) -> Result<Value, RpcError> {
        let p: GeneralSetParams = parse_params(params)?;
        let folder = match p.new_workspaces_folder {
            Some(text) => Some(checked_root(&text).await?),
            None => None,
        };
        let before = self.general.view();
        let after = self
            .general
            .set(GeneralSettings {
                new_workspaces_folder: folder,
            })
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e))?;
        if before != after {
            self.hub.general_changed(&after);
        }
        to_json(after)
    }
}

/// `text` trimmed, when it can be the folder new workspaces go in: absolute, not a network
/// path, and not a file (it need not exist yet).
async fn checked_root(text: &str) -> Result<String, RpcError> {
    let invalid = |why: String| Err(RpcError::new(codes::INVALID_PARAMS, why));
    let text = text.trim().to_owned();
    if text.is_empty() {
        return invalid("newWorkspacesFolder must be a path, or null for the default".into());
    }
    // Before any file system call: touching `\\host\share` makes Windows send NTLM
    // credentials to that host.
    if is_network_path(&text) {
        return invalid(format!(
            "folder {text:?} is a network (UNC) path, which is not accepted"
        ));
    }
    let path = PathBuf::from(&text);
    if !path.is_absolute() {
        return invalid(format!("folder {text:?} is not an absolute path"));
    }
    let is_file = tokio::task::spawn_blocking(move || path.is_file())
        .await
        .unwrap_or(false);
    if is_file {
        return invalid(format!("folder {text:?} is a file"));
    }
    Ok(text)
}
