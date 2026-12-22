//! The runner's imports this plugin uses, in the component only.

use crate::automate::Automations;
use papote_plugin_sdk::component::automation;
use serde_json::Value;

/// The core's `automation.sync`, `automation.state` and `automation.stop`.
pub struct HostAutomations;

impl Automations for HostAutomations {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let answer = automation::request(method, &params.to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("{method} answered no JSON: {e}"))
    }
}
