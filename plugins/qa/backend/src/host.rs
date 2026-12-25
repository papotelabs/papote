//! The runner's imports this plugin uses, in the component only.

use crate::run_watch::Conversations;
use papote_plugin_sdk::component::conversation;
use serde_json::Value;

/// The core's `conversation.list`, to know which runs' turns are over.
pub struct HostConversations;

impl Conversations for HostConversations {
    fn request(&self, method: &str, params: &Value) -> Result<Value, String> {
        let answer = conversation::request(method, &params.to_string())?;
        serde_json::from_str(&answer).map_err(|e| format!("{method} answered no JSON: {e}"))
    }
}
