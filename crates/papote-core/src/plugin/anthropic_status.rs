//! `anthropic.status`: where the Anthropic API provider finds its key, for a wasm plugin (the
//! `anthropic` plugin's settings page). Read-only and ungated, as `claude.status` is: the answer
//! never holds the key, only its place ([`ApiKeyFound`]): saved in Papote's secret store
//! (`secret:anthropic/apiKey`), `ANTHROPIC_API_KEY` in the sidecar's environment (which no
//! plugin can read itself), the store locked, or none.
//!
//! The host reaches it through [`ClaudeStatusSource::anthropic_status`], the same source as
//! `claude.status`: the server answers both from its provider admin.
//!
//! [`ClaudeStatusSource::anthropic_status`]: crate::plugin::claude_status::ClaudeStatusSource::anthropic_status

use crate::provider_list::ApiKeyFound;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The request a wasm plugin's runner relays from `papote:plugin/anthropic.status`: params
/// `{}` (an object, other keys ignored, or none), result an [`AnthropicStatus`]. A native
/// plugin is answered `-32601`.
pub const ANTHROPIC_STATUS: &str = "anthropic.status";

/// The answer of [`ANTHROPIC_STATUS`], checked when asked (the store's names and the
/// environment: cheap, nothing decrypted, nothing sent to Anthropic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnthropicStatus {
    /// Where the key a turn would send is: `"stored"` (the secret store, which wins), `"env"`
    /// (`ANTHROPIC_API_KEY`), `"locked"` (the store is locked and the variable unset) or
    /// `"missing"`. Never whether the key is valid: it is not checked with Anthropic.
    pub api_key: ApiKeyFound,
}

/// The params of [`ANTHROPIC_STATUS`] checked: an object or none; an error, for `-32602`,
/// otherwise.
pub fn check_params(params: &Value) -> Result<(), String> {
    match params {
        Value::Null | Value::Object(_) => Ok(()),
        _ => Err(format!("{ANTHROPIC_STATUS}: the params must be an object")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_answer_names_the_place_never_a_key() {
        let at = |found| serde_json::to_value(AnthropicStatus { api_key: found }).ok();
        assert_eq!(at(ApiKeyFound::Stored), Some(json!({ "apiKey": "stored" })));
        assert_eq!(at(ApiKeyFound::Env), Some(json!({ "apiKey": "env" })));
        assert_eq!(at(ApiKeyFound::Locked), Some(json!({ "apiKey": "locked" })));
        assert_eq!(
            at(ApiKeyFound::Missing),
            Some(json!({ "apiKey": "missing" }))
        );
    }

    #[test]
    fn params_are_an_object_or_none() {
        assert!(check_params(&Value::Null).is_ok());
        assert!(check_params(&json!({ "refresh": true })).is_ok());
        assert!(check_params(&json!([1])).is_err());
        assert!(check_params(&json!("x")).is_err());
    }
}
