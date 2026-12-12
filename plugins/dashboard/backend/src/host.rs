//! The runner's imports this plugin uses, in the component only.

use crate::plugin::Slots;
use papote_plugin_sdk::component::slots;
use serde_json::{Value, json};

/// The core's `slot.list`.
pub struct HostSlots;

impl Slots for HostSlots {
    fn list(&mut self, slot: &str) -> Result<Value, String> {
        let answer = slots::contributions(&json!({ "slot": slot }).to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("slot.list answered no JSON: {e}"))
    }
}
