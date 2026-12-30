//! The names of the workspace's scripts, lent to the QA plugin: Runner fills QA's slot
//! `qa.scripts` (`kind: many`, data; plugin.json `contribute`) with the handler [`HANDLER`], which
//! QA's backend reaches only through the core's `slot.call`, so QA's scenario form can offer the
//! scripts in its "Runner script" field without a grant on `.papote/runner`.
//!
//! It answers `{ names }`, each script's name as written in `runner.json`, in the file's order:
//! nothing else of the file (no command, folder or environment), and nothing of the runs. It
//! reads the file only and never asks the core. A missing file is no names; a file that cannot be
//! read is a failure, which QA takes as no names.

use super::Runner;
use crate::file::{Loaded, SHOWN, entry_name};
use papote_plugin_sdk::RpcError;
use serde_json::{Value, json};

/// The handler QA's slot calls; plugin.json's `contribute` `qa.scripts` names it.
pub const HANDLER: &str = "scriptNames";

impl Runner {
    /// `{ names }`: the scripts' names as the file holds them. The call's params (`workspace`,
    /// `slot`, `args`) are the core's and carry nothing the answer depends on.
    pub(super) fn script_names(&self) -> Result<Value, RpcError> {
        match self.file.load().map_err(RpcError::failed)? {
            Loaded::Missing => Ok(json!({ "names": [] })),
            Loaded::Read { scripts, .. } => {
                let names: Vec<&str> = scripts.entries.iter().filter_map(|e| entry_name(&e.raw)).collect();
                Ok(json!({ "names": names }))
            }
            Loaded::Unreadable { reason, .. } => Err(RpcError::failed(format!("{SHOWN} cannot be read: {reason}"))),
        }
    }
}

#[cfg(test)]
#[path = "plugin_names_tests.rs"]
mod tests;
