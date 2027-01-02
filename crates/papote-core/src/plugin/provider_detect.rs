//! `provider.detect`: a plugin asks Papote to check again the provider whose id is its own (a
//! plugin `x` has the provider `x` checked), as **Detect** does for it, after it changed what
//! that provider offers (a model downloaded or deleted). The new model list reaches the engine's
//! providers and every window (`providers.changed`), with no press in Settings.
//!
//! Three rules keep it from being a way to run Detect in a loop or to learn anything:
//! - **Gated**: only a plugin whose grant holds `permissions.host: ["provider.detect"]`
//!   ([`crate::plugin::host::HostCapability::ProviderDetect`]), read at each request.
//! - **Narrow**: only its own provider is checked, never the others, so no other provider's key
//!   is sent anywhere. A plugin whose id is no provider Papote runs is refused ([`provider_of`]).
//! - **Merged and spaced**: a check of one provider starts at most once per [`DETECT_GAP_MS`].
//!   A request while its check runs joins it, and since that check may have read the provider
//!   before the change, one more check runs at the end of the gap; a request sooner than the
//!   gap after the last start runs none now. Every request until then is merged into that one
//!   check ([`ProviderDetected::pending`]).
//!
//! The answer says which provider and whether the check is done: never a key, a path, an account
//! or the list itself. The host reaches the server through
//! [`crate::plugin::provider_status::ProviderStatusSource::detect`].

use crate::provider_pick::Picked;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The request a wasm plugin's runner relays from `papote:plugin/provider.detect`, and that a
/// native backend sends itself on its channel: params `{ "provider"?: string }` ([`params`];
/// other keys, such as a native backend's `serving`, are ignored), result a [`ProviderDetected`].
/// Both are answered by the same rules.
pub const PROVIDER_DETECT: &str = "provider.detect";

/// The least time between the starts of two checks of one provider asked by plugins, in
/// milliseconds. Sooner requests are merged into one check at the end of the gap.
pub const DETECT_GAP_MS: u64 = 10_000;

/// The answer of [`PROVIDER_DETECT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderDetected {
    /// The provider checked: the plugin's own id.
    pub provider: String,
    /// `false`: this request started the check, which ran, and what it found is applied and told
    /// to every window. `true`: its check is still to come or still runs (it came while one ran,
    /// or sooner than [`DETECT_GAP_MS`] after the last start, or the check outlasted the wait):
    /// applied and told to every window then.
    pub pending: bool,
}

/// The params of [`PROVIDER_DETECT`]: `provider`, absent for the caller's own. An error, for
/// `-32602`, when the params are not an object (or null) or `provider` is not a string. Other
/// keys are ignored.
pub fn params(params: &Value) -> Result<Option<String>, String> {
    let fields = match params {
        Value::Null => return Ok(None),
        Value::Object(fields) => fields,
        _ => return Err(format!("{PROVIDER_DETECT}: the params must be an object")),
    };
    match fields.get("provider") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) => Ok(Some(id.clone())),
        Some(_) => Err(format!("{PROVIDER_DETECT}: provider must be a string")),
    }
}

/// The provider `plugin` may have checked again: the one whose id is its own, whether `asked` is
/// absent or names it. Another id, or a plugin whose id is no provider Papote runs, is refused
/// with the words answered `-32001`.
pub fn provider_of(plugin: &str, asked: Option<&str>) -> Result<Picked, String> {
    if let Some(id) = asked.filter(|id| *id != plugin) {
        return Err(format!(
            "{PROVIDER_DETECT}: the plugin {plugin:?} has only the provider {plugin:?} checked, not {id:?}"
        ));
    }
    Picked::parse(plugin).ok_or_else(|| {
        format!(
            "{PROVIDER_DETECT}: {plugin:?} is no provider Papote runs: a plugin has only the \
             provider of its own id checked"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_params_name_at_most_the_callers_own_provider() {
        assert_eq!(params(&Value::Null), Ok(None));
        assert_eq!(params(&json!({})), Ok(None));
        assert_eq!(params(&json!({ "provider": null, "x": 1 })), Ok(None));
        assert_eq!(
            params(&json!({ "provider": "mistral" })),
            Ok(Some("mistral".to_owned()))
        );
        assert!(params(&json!([])).is_err());
        assert!(params(&json!({ "provider": 3 })).is_err());
    }

    #[test]
    fn only_a_plugin_whose_id_is_a_provider_has_it_checked() {
        assert_eq!(provider_of("mistral", None), Ok(Picked::Mistral));
        assert_eq!(provider_of("mistral", Some("mistral")), Ok(Picked::Mistral));
        let other = provider_of("mistral", Some("openai")).unwrap_err();
        assert!(other.contains("not \"openai\""), "{other}");
        let none = provider_of("notes", None).unwrap_err();
        assert!(none.contains("no provider Papote runs"), "{none}");
        // A provider's id only, never another spelling.
        assert!(provider_of("Mistral", None).is_err());
    }

    #[test]
    fn the_answer_holds_the_provider_and_whether_it_is_done_only() {
        let answer = ProviderDetected {
            provider: "mistral".into(),
            pending: true,
        };
        assert_eq!(
            serde_json::to_value(answer).unwrap(),
            json!({ "provider": "mistral", "pending": true })
        );
    }
}
