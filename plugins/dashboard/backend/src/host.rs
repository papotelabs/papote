//! The runner's imports this plugin uses, in the component only.

use crate::automate::Automations;
use crate::conversations::Conversations;
use crate::plugin::Slots;
use papote_plugin_sdk::component::{automation, conversation, slots};
use serde_json::{Value, json};

/// The core's `slot.list`.
pub struct HostSlots;

impl Slots for HostSlots {
    fn list(&mut self, slot: &str) -> Result<Value, String> {
        let answer = slots::contributions(&json!({ "slot": slot }).to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("slot.list answered no JSON: {e}"))
    }
}

/// The core's `conversation.list`, for the conversation panels.
pub struct HostConversations;

impl Conversations for HostConversations {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let answer = conversation::request(method, &params.to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("{method} answered no JSON: {e}"))
    }
}

/// The core's `automation.sync`, `automation.state` and `automation.stop`.
pub struct HostAutomations;

impl Automations for HostAutomations {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let answer = automation::request(method, &params.to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("{method} answered no JSON: {e}"))
    }
}
