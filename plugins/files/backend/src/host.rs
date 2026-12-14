//! The component's imports: the runner's programs (`papote:process`), the core's `slot.call`
//! (`papote:plugin/slots`) and the system trash (`papote:plugin/trash`), behind the traits the
//! logic is tested through.

use crate::extend::Slots;
use crate::rg::{Programs, RunOutput};
use crate::trash::{RestoreError, Trash};
use papote_plugin_sdk::component::slots;
use papote_plugin_sdk::component::trash::{self, TrashError};
use papote_plugin_sdk::programs::{self, Request};
use serde_json::Value;
use std::path::Path;

/// Programs run by the runner, in a root's folder.
pub struct Runner;

impl Programs for Runner {
    /// `Err` is the runner's refusal as `program-missing: rg`, `not-granted: rg`…
    fn run(&mut self, cwd: &Path, program: &str, args: &[String], timeout_ms: Option<u32>) -> Result<RunOutput, String> {
        let mut request = Request::new(program, args.iter().cloned()).cwd(&cwd.to_string_lossy());
        if let Some(ms) = timeout_ms {
            request = request.timeout_ms(ms);
        }
        programs::run(&request, None).map_err(|e| e.to_string())
    }
}

/// The runner's system trash (`papote:plugin/trash`), with its undo copy.
pub struct HostTrash;

impl Trash for HostTrash {
    fn trash(&mut self, guest: &str) -> Result<Option<String>, String> {
        trash::trash(guest).map_err(|e| match e {
            TrashError::NotGranted(why) => format!("{why}: nothing was deleted"),
            TrashError::NotFound(_) => "that is not there any more: nothing was deleted".into(),
            TrashError::Unsupported(_) => "this drive has no trash: nothing was deleted".into(),
            TrashError::Exists(why) | TrashError::Failed(why) => format!("the system trash failed ({why}): nothing was deleted"),
            TrashError::Expired => "the system trash failed: nothing was deleted".into(),
        })
    }

    fn restore(&mut self, token: &str) -> Result<(), RestoreError> {
        trash::restore(token).map_err(|e| match e {
            TrashError::Exists(_) => RestoreError::Exists,
            TrashError::Expired => RestoreError::Gone,
            TrashError::NotGranted(why) | TrashError::NotFound(why) | TrashError::Unsupported(why) | TrashError::Failed(why) => {
                RestoreError::Other(format!("could not put it back: {why}"))
            }
        })
    }
}

/// The core's `slot.call`.
pub struct HostSlots;

impl Slots for HostSlots {
    fn call(&mut self, params: &Value) -> Result<Value, String> {
        let answer = slots::call(&params.to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("slot.call answered no JSON: {e}"))
    }
}
