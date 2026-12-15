//! `general.get` and `general.set`: the Papote-wide settings of this computer
//! ([`papote_core::general`], Settings › General). No workspace.
//!
//! `general.set` is a patch ([`GeneralSetParams`]): a field absent is left as it is, `null`
//! puts its default back. A change is written before it is answered, then every window hears
//! `general.changed` with the whole [`papote_core::general::GeneralSettingsView`], the window
//! that made it included. Codes: `-32602` for a folder that is not an absolute local path or
//! names a file, for an exact title model no provider offers now, and for
//! `automationConcurrency` or `automationRunsKept` out of its range; `-32603` when the file
//! cannot be written (nothing changed).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::agent_file::AgentModel;
use papote_core::general::{GeneralSetParams, GeneralSettingsView};
use papote_core::plugin::granted_roots::is_network_path;
use papote_core::tiers::check_tier;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use ts_rs::TS;

/// `general.get` params: none. Answers [`papote_core::general::GeneralSettingsView`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct GeneralGetParams {}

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
        to_json(self.patch_general(parse_params(params)?).await?)
    }

    /// Applies a patch, for `general.set` and the agents' `papote.set_global_settings`
    /// ([`crate::global_settings`]) alike: checked, saved and told to every window. Answers
    /// the view after the change.
    pub(crate) async fn patch_general(
        &self,
        mut p: GeneralSetParams,
    ) -> Result<GeneralSettingsView, RpcError> {
        p.check()
            .map_err(|e| RpcError::new(codes::INVALID_PARAMS, e))?;
        if let Some(Some(text)) = &p.new_workspaces_folder {
            p.new_workspaces_folder = Some(Some(checked_root(text).await?));
        }
        if let Some(Some(model)) = &p.auto_title_model {
            self.check_title_model(model)?;
        }
        let (before, after) = self
            .general
            .patch(&p)
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e))?;
        if before != after {
            self.hub.general_changed(&after);
            // A raised `automationConcurrency` gives waiting runs their places now.
            self.automation_scheduler.settings_changed();
        }
        Ok(after)
    }

    /// An exact title model must be one an offered provider has, unless it is the one saved
    /// already (kept while its provider is away, as a tier's choice is). A tier always passes:
    /// it is mapped when a title is written.
    fn check_title_model(&self, model: &AgentModel) -> Result<(), RpcError> {
        let AgentModel::Exact {
            provider,
            model: id,
        } = model
        else {
            return Ok(());
        };
        if self.general.settings().auto_title_model.as_ref() == Some(model) {
            return Ok(());
        }
        check_tier(&self.engine.provider_set().options(), provider, Some(id))
            .map_err(|e| RpcError::new(codes::INVALID_PARAMS, format!("autoTitleModel: {e}")))
    }
}

/// `text` trimmed, when it can be the folder new workspaces go in: absolute, not a network
/// path, and not a file (it need not exist yet).
pub(crate) async fn checked_root(text: &str) -> Result<String, RpcError> {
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
    let file = tokio::task::spawn_blocking(move || file_on_the_way(&path))
        .await
        .unwrap_or(None);
    match file {
        Some(file) if file.as_os_str() == text.as_str() => {
            invalid(format!("folder {text:?} is a file"))
        }
        Some(file) => invalid(format!(
            "folder {text:?} cannot be made: {:?} is a file",
            file.display().to_string()
        )),
        None => Ok(text),
    }
}

/// The first of `path` and its parents, nearest first, that exists and is not a folder:
/// `path` could never be made a folder then. A path missing under a folder has none. A
/// lookup that fails for another reason than a missing entry ends the walk with none, as a
/// failed lookup was always taken: the folder is made, or refused, when first needed.
fn file_on_the_way(path: &std::path::Path) -> Option<PathBuf> {
    use std::io::ErrorKind;
    for at in path.ancestors() {
        match std::fs::metadata(at) {
            Ok(meta) if meta.is_dir() => return None,
            Ok(_) => return Some(at.to_path_buf()),
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
            Err(_) => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::file_on_the_way;

    #[test]
    fn a_folder_under_a_file_is_found_and_a_missing_one_under_a_folder_is_not() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(file_on_the_way(&file), Some(file.clone()));
        assert_eq!(
            file_on_the_way(&file.join("sub").join("deeper")),
            Some(file)
        );
        assert_eq!(
            file_on_the_way(&tmp.path().join("new").join("deeper")),
            None
        );
        assert_eq!(file_on_the_way(tmp.path()), None);
    }
}
